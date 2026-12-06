//! Line preconditioners for radius-2 MOL operators:
//!
//! * [`LinePentadiagonalPreconditioner`]: exact allocation-free pentadiagonal line inverse
//!   (`m <= 5` stack-array pivoted LU, `m >= 6` non-periodic `O(m)` banded pentadiagonal LU, and
//!   `m >= 6` periodic **bordered-2 Schur-complement** cyclic pentadiagonal factorization). Never
//!   truncates radius-2 stencils to an indefinite tridiagonal matrix.
//! * [`LineLowOrderSpdPreconditioner`]: strictly diagonally dominant, mathematically guaranteed
//!   `W`-SPD auxiliary radius-1 conductance line preconditioner for all `shift > 0` (exact Thomas
//!   plus bordered-1 Schur complement for periodic lines).
//! * [`MolLineStagePreconditioner`]: [`crate::StagePreconditioner`] adapter wrapping either line
//!   preconditioner for preconditioned matrix-free RODAS5P stage solves with zero heap allocations
//!   in `prepare` and `apply`.

use rodas5p_core::{CoreError, CoreResult, Preconditioner, PreconditionerSide};

use super::cartesian_sbp4::AxisOperator1d;
use super::{
    AllenCahn4Sbp, Brusselator4Sbp, CartesianLaplacian4Sbp, DirichletSmallNPolicy, GrayScott4Sbp,
    SphereLaplacian4Fv,
};
use crate::StagePreconditioner;
use crate::mol::{
    Boundary, CartesianGrid, LineLayout, MolOperator, OperatorStructure, SparsityPattern,
    SphereGrid, check_len, invalid,
};

const NONE: usize = usize::MAX;

/// Stable identifier of [`MolLineStagePreconditioner`] backed by [`LinePentadiagonalPreconditioner`].
pub const LINE_PENTA_STAGE_PRECONDITIONER_ID: &str = "mol-v2-r2-line-pentadiagonal-v1";

/// Stable identifier of [`MolLineStagePreconditioner`] backed by [`LineLowOrderSpdPreconditioner`].
pub const LINE_LOW_ORDER_SPD_STAGE_PRECONDITIONER_ID: &str = "mol-v2-r2-line-low-order-spd-v1";

#[derive(Clone, Debug)]
enum PentaStorage {
    /// Exact dense partial-pivoted LU for short lines (`m <= 5`, periodic or non-periodic).
    SmallDense {
        dense_pos: Vec<usize>,
        dense_lu: Vec<f64>,
        dense_piv: Vec<usize>,
    },
    /// Exact `O(m)` banded pentadiagonal LU for non-periodic lines (`m >= 6`).
    BandedNonPeriodic {
        m2_pos: Vec<usize>,
        m1_pos: Vec<usize>,
        diag_pos: Vec<usize>,
        p1_pos: Vec<usize>,
        p2_pos: Vec<usize>,
        l2: Vec<f64>,
        l1: Vec<f64>,
        inv_d: Vec<f64>,
        u1: Vec<f64>,
        u2: Vec<f64>,
    },
    /// Exact bordered-2 Schur-complement cyclic pentadiagonal factorization (`m >= 6`, periodic).
    /// Interior block `B = M[0..k, 0..k]` (`k = m - 2 >= 4`) is pure non-periodic pentadiagonal;
    /// border rows/columns `{k, k+1}` couple to `{0, 1, k-2, k-1}` and reduce to an explicit `2x2`
    /// Schur complement `S2 = C - V B^{-1} U`.
    Bordered2Periodic {
        k: usize,
        b_m2_pos: Vec<usize>,
        b_m1_pos: Vec<usize>,
        b_diag_pos: Vec<usize>,
        b_p1_pos: Vec<usize>,
        b_p2_pos: Vec<usize>,
        u_pos: Vec<[usize; 6]>,
        v_pos: Vec<[usize; 6]>,
        c_pos: Vec<[usize; 4]>,
        l2: Vec<f64>,
        l1: Vec<f64>,
        inv_d: Vec<f64>,
        u1: Vec<f64>,
        u2: Vec<f64>,
        z0: Vec<f64>,
        z1: Vec<f64>,
        v_vals: Vec<[f64; 6]>,
        s2_inv: Vec<[f64; 4]>,
    },
}

/// Exact line-pentadiagonal right preconditioner for `W = shift I - J` along one grid axis.
///
/// Retains the diagonal and all couplings of `J` within distance `<= 2` (with exact cyclic
/// wrap-around on periodic axes) along `axis`, drops cross-axis couplings, and factors every line
/// exactly. Allocates all buffers once in [`Self::new`]; [`Self::update`],
/// [`Self::update_from_values`], and [`Preconditioner::apply`] perform zero heap allocations.
#[derive(Clone, Debug)]
pub struct LinePentadiagonalPreconditioner {
    layout: LineLayout,
    pattern: SparsityPattern,
    n: usize,
    values: Vec<f64>,
    storage: PentaStorage,
    ready: bool,
}

#[inline]
fn read_entry(values: &[f64], pos: usize) -> f64 {
    if pos == NONE { 0.0 } else { values[pos] }
}

fn singular_line(what: &str, line: usize) -> CoreError {
    CoreError::LinearSolve(format!("{what}: zero or non-finite pivot on line {line}"))
}

struct PentaPosSlices<'a> {
    m2: &'a [usize],
    m1: &'a [usize],
    diag: &'a [usize],
    p1: &'a [usize],
    p2: &'a [usize],
}

struct PentaFactors<'a> {
    l2: &'a [f64],
    l1: &'a [f64],
    inv_d: &'a [f64],
    u1: &'a [f64],
    u2: &'a [f64],
}

struct PentaFactorsMut<'a> {
    l2: &'a mut [f64],
    l1: &'a mut [f64],
    inv_d: &'a mut [f64],
    u1: &'a mut [f64],
    u2: &'a mut [f64],
}

#[inline]
fn factor_banded_penta_line(
    shift: f64,
    values: &[f64],
    pos: PentaPosSlices<'_>,
    fac: &mut PentaFactorsMut<'_>,
    line: usize,
) -> CoreResult<()> {
    let k = pos.diag.len();
    for p in 0..k {
        let e = if p >= 2 {
            -read_entry(values, pos.m2[p])
        } else {
            0.0
        };
        let a = if p >= 1 {
            -read_entry(values, pos.m1[p])
        } else {
            0.0
        };
        let b = shift - read_entry(values, pos.diag[p]);
        let c = if p + 1 < k {
            -read_entry(values, pos.p1[p])
        } else {
            0.0
        };
        let f = if p + 2 < k {
            -read_entry(values, pos.p2[p])
        } else {
            0.0
        };

        let l2_p = if p >= 2 { e * fac.inv_d[p - 2] } else { 0.0 };
        let l1_p = if p >= 1 {
            let num = if p >= 2 { a - l2_p * fac.u1[p - 2] } else { a };
            num * fac.inv_d[p - 1]
        } else {
            0.0
        };
        let mut d_p = b;
        if p >= 1 {
            d_p -= l1_p * fac.u1[p - 1];
        }
        if p >= 2 {
            d_p -= l2_p * fac.u2[p - 2];
        }
        if !(d_p.is_finite() && d_p != 0.0) {
            return Err(singular_line("line pentadiagonal preconditioner", line));
        }
        let inv_dp = 1.0 / d_p;
        let u1_p = if p >= 1 { c - l1_p * fac.u2[p - 1] } else { c };
        let u2_p = f;
        if !(inv_dp.is_finite()
            && l2_p.is_finite()
            && l1_p.is_finite()
            && u1_p.is_finite()
            && u2_p.is_finite())
        {
            return Err(singular_line("line pentadiagonal preconditioner", line));
        }
        fac.l2[p] = l2_p;
        fac.l1[p] = l1_p;
        fac.inv_d[p] = inv_dp;
        fac.u1[p] = u1_p;
        fac.u2[p] = u2_p;
    }
    Ok(())
}

#[inline]
fn penta_lu_solve_inplace(fac: PentaFactors<'_>, buf: &mut [f64]) {
    let k = buf.len();
    if k >= 2 {
        buf[1] -= fac.l1[1] * buf[0];
    }
    for p in 2..k {
        buf[p] -= fac.l1[p] * buf[p - 1] + fac.l2[p] * buf[p - 2];
    }
    if k >= 1 {
        buf[k - 1] *= fac.inv_d[k - 1];
    }
    if k >= 2 {
        buf[k - 2] = (buf[k - 2] - fac.u1[k - 2] * buf[k - 1]) * fac.inv_d[k - 2];
    }
    for p in (0..k.saturating_sub(2)).rev() {
        buf[p] = (buf[p] - fac.u1[p] * buf[p + 1] - fac.u2[p] * buf[p + 2]) * fac.inv_d[p];
    }
}

#[inline]
fn penta_lu_solve_strided(
    layout: LineLayout,
    line: usize,
    fac: PentaFactors<'_>,
    x: &[f64],
    y: &mut [f64],
) {
    let k = fac.inv_d.len();
    if k == 0 {
        return;
    }
    let idx0 = layout.index(line, 0);
    let mut ym2 = x[idx0];
    y[idx0] = ym2;
    if k == 1 {
        y[idx0] *= fac.inv_d[0];
        return;
    }
    let idx1 = layout.index(line, 1);
    let mut ym1 = x[idx1] - fac.l1[1] * ym2;
    y[idx1] = ym1;
    for p in 2..k {
        let idx = layout.index(line, p);
        let cur = x[idx] - fac.l1[p] * ym1 - fac.l2[p] * ym2;
        y[idx] = cur;
        ym2 = ym1;
        ym1 = cur;
    }
    let idx_last = layout.index(line, k - 1);
    let mut yp2 = y[idx_last] * fac.inv_d[k - 1];
    y[idx_last] = yp2;
    let idx_prev = layout.index(line, k - 2);
    let mut yp1 = (y[idx_prev] - fac.u1[k - 2] * yp2) * fac.inv_d[k - 2];
    y[idx_prev] = yp1;
    for p in (0..k - 2).rev() {
        let idx = layout.index(line, p);
        let cur = (y[idx] - fac.u1[p] * yp1 - fac.u2[p] * yp2) * fac.inv_d[p];
        y[idx] = cur;
        yp2 = yp1;
        yp1 = cur;
    }
}

impl LinePentadiagonalPreconditioner {
    /// Allocates all buffers for the lines of `axis` of `structure`. No further heap allocations
    /// occur in [`Self::update`], [`Self::update_from_values`], or [`Preconditioner::apply`].
    pub fn new(structure: &OperatorStructure, axis: usize) -> CoreResult<Self> {
        let layout = *structure
            .lines()
            .iter()
            .find(|l| l.axis == axis)
            .ok_or_else(|| invalid("the operator declares no line layout for this axis"))?;
        let n = structure.dimension();
        let m = layout.length;
        if m == 0 || layout.count * m != n {
            return Err(invalid("line layout does not cover the state"));
        }
        let pattern = structure.pattern();
        let storage = if m <= 5 {
            let mm = m * m;
            let mut dense_pos = vec![NONE; layout.count * mm];
            for line in 0..layout.count {
                let base = line * mm;
                for r in 0..m {
                    let row = layout.index(line, r);
                    for c in 0..m {
                        let col = layout.index(line, c);
                        dense_pos[base + r * m + c] = pattern.position(row, col).unwrap_or(NONE);
                    }
                }
            }
            PentaStorage::SmallDense {
                dense_pos,
                dense_lu: vec![0.0; layout.count * mm],
                dense_piv: vec![0usize; layout.count * m],
            }
        } else if !layout.periodic {
            let mut m2_pos = vec![NONE; n];
            let mut m1_pos = vec![NONE; n];
            let mut diag_pos = vec![NONE; n];
            let mut p1_pos = vec![NONE; n];
            let mut p2_pos = vec![NONE; n];
            for line in 0..layout.count {
                let base = line * m;
                for p in 0..m {
                    let row = layout.index(line, p);
                    diag_pos[base + p] = pattern.diagonal_positions()[row];
                    if p >= 2 {
                        m2_pos[base + p] = pattern
                            .position(row, layout.index(line, p - 2))
                            .unwrap_or(NONE);
                    }
                    if p >= 1 {
                        m1_pos[base + p] = pattern
                            .position(row, layout.index(line, p - 1))
                            .unwrap_or(NONE);
                    }
                    if p + 1 < m {
                        p1_pos[base + p] = pattern
                            .position(row, layout.index(line, p + 1))
                            .unwrap_or(NONE);
                    }
                    if p + 2 < m {
                        p2_pos[base + p] = pattern
                            .position(row, layout.index(line, p + 2))
                            .unwrap_or(NONE);
                    }
                }
            }
            PentaStorage::BandedNonPeriodic {
                m2_pos,
                m1_pos,
                diag_pos,
                p1_pos,
                p2_pos,
                l2: vec![0.0; n],
                l1: vec![0.0; n],
                inv_d: vec![0.0; n],
                u1: vec![0.0; n],
                u2: vec![0.0; n],
            }
        } else {
            let k = m - 2;
            let total_k = layout.count * k;
            let mut b_m2_pos = vec![NONE; total_k];
            let mut b_m1_pos = vec![NONE; total_k];
            let mut b_diag_pos = vec![NONE; total_k];
            let mut b_p1_pos = vec![NONE; total_k];
            let mut b_p2_pos = vec![NONE; total_k];
            let mut u_pos = vec![[NONE; 6]; layout.count];
            let mut v_pos = vec![[NONE; 6]; layout.count];
            let mut c_pos = vec![[NONE; 4]; layout.count];
            for line in 0..layout.count {
                let base = line * k;
                for p in 0..k {
                    let row = layout.index(line, p);
                    b_diag_pos[base + p] = pattern.diagonal_positions()[row];
                    if p >= 2 {
                        b_m2_pos[base + p] = pattern
                            .position(row, layout.index(line, p - 2))
                            .unwrap_or(NONE);
                    }
                    if p >= 1 {
                        b_m1_pos[base + p] = pattern
                            .position(row, layout.index(line, p - 1))
                            .unwrap_or(NONE);
                    }
                    if p + 1 < k {
                        b_p1_pos[base + p] = pattern
                            .position(row, layout.index(line, p + 1))
                            .unwrap_or(NONE);
                    }
                    if p + 2 < k {
                        b_p2_pos[base + p] = pattern
                            .position(row, layout.index(line, p + 2))
                            .unwrap_or(NONE);
                    }
                }
                let i0 = layout.index(line, 0);
                let i1 = layout.index(line, 1);
                let ikm2 = layout.index(line, k - 2);
                let ikm1 = layout.index(line, k - 1);
                let ik = layout.index(line, k);
                let ik1 = layout.index(line, k + 1);
                u_pos[line] = [
                    pattern.position(i0, ik).unwrap_or(NONE),
                    pattern.position(ikm2, ik).unwrap_or(NONE),
                    pattern.position(ikm1, ik).unwrap_or(NONE),
                    pattern.position(i0, ik1).unwrap_or(NONE),
                    pattern.position(i1, ik1).unwrap_or(NONE),
                    pattern.position(ikm1, ik1).unwrap_or(NONE),
                ];
                v_pos[line] = [
                    pattern.position(ik, i0).unwrap_or(NONE),
                    pattern.position(ik, ikm2).unwrap_or(NONE),
                    pattern.position(ik, ikm1).unwrap_or(NONE),
                    pattern.position(ik1, i0).unwrap_or(NONE),
                    pattern.position(ik1, i1).unwrap_or(NONE),
                    pattern.position(ik1, ikm1).unwrap_or(NONE),
                ];
                c_pos[line] = [
                    pattern.diagonal_positions()[ik],
                    pattern.position(ik, ik1).unwrap_or(NONE),
                    pattern.position(ik1, ik).unwrap_or(NONE),
                    pattern.diagonal_positions()[ik1],
                ];
            }
            PentaStorage::Bordered2Periodic {
                k,
                b_m2_pos,
                b_m1_pos,
                b_diag_pos,
                b_p1_pos,
                b_p2_pos,
                u_pos,
                v_pos,
                c_pos,
                l2: vec![0.0; total_k],
                l1: vec![0.0; total_k],
                inv_d: vec![0.0; total_k],
                u1: vec![0.0; total_k],
                u2: vec![0.0; total_k],
                z0: vec![0.0; total_k],
                z1: vec![0.0; total_k],
                v_vals: vec![[0.0; 6]; layout.count],
                s2_inv: vec![[0.0; 4]; layout.count],
            }
        };

        Ok(Self {
            layout,
            pattern: pattern.clone(),
            n,
            values: vec![0.0; pattern.nnz()],
            storage,
            ready: false,
        })
    }

    /// The line layout inverted by this preconditioner.
    pub fn layout(&self) -> LineLayout {
        self.layout
    }

    /// Evaluates the operator's Jacobian at `(t, u)` and factors the pentadiagonal lines for
    /// `shift`. Zero heap allocations.
    pub fn update(
        &mut self,
        op: &dyn MolOperator,
        t: f64,
        u: &[f64],
        shift: f64,
    ) -> CoreResult<()> {
        self.ready = false;
        let structure = op.structure();
        check_len(self.n, structure.dimension(), "line pentadiagonal operator")?;
        if structure.pattern() != &self.pattern || !structure.lines().contains(&self.layout) {
            return Err(invalid(
                "line pentadiagonal operator pattern or layout changed",
            ));
        }
        op.jacobian_values_into(t, u, &mut self.values)?;
        self.factor(shift)
    }

    /// Factors the pentadiagonal lines from pre-assembled CSC Jacobian `values` for `shift`.
    /// Zero heap allocations.
    pub fn update_from_values(&mut self, values: &[f64], shift: f64) -> CoreResult<()> {
        self.ready = false;
        check_len(self.values.len(), values.len(), "line pentadiagonal values")?;
        self.values.copy_from_slice(values);
        self.factor(shift)
    }

    fn factor(&mut self, shift: f64) -> CoreResult<()> {
        if !shift.is_finite() {
            return Err(CoreError::NonFinite(
                "line pentadiagonal preconditioner shift is not finite".into(),
            ));
        }
        let m = self.layout.length;
        let count = self.layout.count;
        let values = &self.values;

        match &mut self.storage {
            PentaStorage::SmallDense {
                dense_pos,
                dense_lu,
                dense_piv,
            } => {
                let mm = m * m;
                for line in 0..count {
                    let base = line * mm;
                    let mut a = [0.0f64; 25];
                    let mut piv = [0usize; 5];
                    for (idx, slot) in piv.iter_mut().enumerate().take(m) {
                        *slot = idx;
                    }
                    for r in 0..m {
                        for c in 0..m {
                            let val = read_entry(values, dense_pos[base + r * m + c]);
                            a[r * m + c] = if r == c { shift - val } else { -val };
                        }
                    }
                    for k in 0..m {
                        let mut piv_row = k;
                        let mut max_abs = a[k * m + k].abs();
                        for r in (k + 1)..m {
                            let v = a[r * m + k].abs();
                            if v > max_abs {
                                max_abs = v;
                                piv_row = r;
                            }
                        }
                        if !(max_abs.is_finite() && max_abs != 0.0) {
                            return Err(singular_line("line pentadiagonal preconditioner", line));
                        }
                        if piv_row != k {
                            for c in 0..m {
                                a.swap(k * m + c, piv_row * m + c);
                            }
                            piv.swap(k, piv_row);
                        }
                        let diag = a[k * m + k];
                        for r in (k + 1)..m {
                            let mult = a[r * m + k] / diag;
                            if !mult.is_finite() {
                                return Err(singular_line(
                                    "line pentadiagonal preconditioner",
                                    line,
                                ));
                            }
                            a[r * m + k] = mult;
                            for c in (k + 1)..m {
                                a[r * m + c] -= mult * a[k * m + c];
                            }
                        }
                    }
                    dense_lu[base..base + mm].copy_from_slice(&a[..mm]);
                    dense_piv[line * m..(line + 1) * m].copy_from_slice(&piv[..m]);
                }
            }
            PentaStorage::BandedNonPeriodic {
                m2_pos,
                m1_pos,
                diag_pos,
                p1_pos,
                p2_pos,
                l2,
                l1,
                inv_d,
                u1,
                u2,
            } => {
                for line in 0..count {
                    let base = line * m;
                    let end = base + m;
                    let mut fac = PentaFactorsMut {
                        l2: &mut l2[base..end],
                        l1: &mut l1[base..end],
                        inv_d: &mut inv_d[base..end],
                        u1: &mut u1[base..end],
                        u2: &mut u2[base..end],
                    };
                    factor_banded_penta_line(
                        shift,
                        values,
                        PentaPosSlices {
                            m2: &m2_pos[base..end],
                            m1: &m1_pos[base..end],
                            diag: &diag_pos[base..end],
                            p1: &p1_pos[base..end],
                            p2: &p2_pos[base..end],
                        },
                        &mut fac,
                        line,
                    )?;
                }
            }
            PentaStorage::Bordered2Periodic {
                k,
                b_m2_pos,
                b_m1_pos,
                b_diag_pos,
                b_p1_pos,
                b_p2_pos,
                u_pos,
                v_pos,
                c_pos,
                l2,
                l1,
                inv_d,
                u1,
                u2,
                z0,
                z1,
                v_vals,
                s2_inv,
            } => {
                let kk = *k;
                for line in 0..count {
                    let base = line * kk;
                    let end = base + kk;
                    let mut fac_mut = PentaFactorsMut {
                        l2: &mut l2[base..end],
                        l1: &mut l1[base..end],
                        inv_d: &mut inv_d[base..end],
                        u1: &mut u1[base..end],
                        u2: &mut u2[base..end],
                    };
                    factor_banded_penta_line(
                        shift,
                        values,
                        PentaPosSlices {
                            m2: &b_m2_pos[base..end],
                            m1: &b_m1_pos[base..end],
                            diag: &b_diag_pos[base..end],
                            p1: &b_p1_pos[base..end],
                            p2: &b_p2_pos[base..end],
                        },
                        &mut fac_mut,
                        line,
                    )?;

                    let fac = PentaFactors {
                        l2: &l2[base..end],
                        l1: &l1[base..end],
                        inv_d: &inv_d[base..end],
                        u1: &u1[base..end],
                        u2: &u2[base..end],
                    };

                    let up = u_pos[line];
                    let z0_slice = &mut z0[base..end];
                    z0_slice.fill(0.0);
                    z0_slice[0] = -read_entry(values, up[0]);
                    z0_slice[kk - 2] = -read_entry(values, up[1]);
                    z0_slice[kk - 1] = -read_entry(values, up[2]);
                    penta_lu_solve_inplace(
                        PentaFactors {
                            l2: fac.l2,
                            l1: fac.l1,
                            inv_d: fac.inv_d,
                            u1: fac.u1,
                            u2: fac.u2,
                        },
                        z0_slice,
                    );

                    let z1_slice = &mut z1[base..end];
                    z1_slice.fill(0.0);
                    z1_slice[0] = -read_entry(values, up[3]);
                    z1_slice[1] = -read_entry(values, up[4]);
                    z1_slice[kk - 1] = -read_entry(values, up[5]);
                    penta_lu_solve_inplace(fac, z1_slice);

                    let vp = v_pos[line];
                    let vv = [
                        -read_entry(values, vp[0]),
                        -read_entry(values, vp[1]),
                        -read_entry(values, vp[2]),
                        -read_entry(values, vp[3]),
                        -read_entry(values, vp[4]),
                        -read_entry(values, vp[5]),
                    ];
                    v_vals[line] = vv;

                    let cp = c_pos[line];
                    let c00 = shift - read_entry(values, cp[0]);
                    let c01 = -read_entry(values, cp[1]);
                    let c10 = -read_entry(values, cp[2]);
                    let c11 = shift - read_entry(values, cp[3]);

                    let vz00 =
                        vv[0] * z0_slice[0] + vv[1] * z0_slice[kk - 2] + vv[2] * z0_slice[kk - 1];
                    let vz01 =
                        vv[0] * z1_slice[0] + vv[1] * z1_slice[kk - 2] + vv[2] * z1_slice[kk - 1];
                    let vz10 = vv[3] * z0_slice[0] + vv[4] * z0_slice[1] + vv[5] * z0_slice[kk - 1];
                    let vz11 = vv[3] * z1_slice[0] + vv[4] * z1_slice[1] + vv[5] * z1_slice[kk - 1];

                    let s00 = c00 - vz00;
                    let s01 = c01 - vz01;
                    let s10 = c10 - vz10;
                    let s11 = c11 - vz11;
                    let det = s00 * s11 - s01 * s10;
                    let inv_det = 1.0 / det;
                    if !(det.is_finite() && det != 0.0 && inv_det.is_finite()) {
                        return Err(singular_line("line pentadiagonal preconditioner", line));
                    }
                    let inv = [s11 * inv_det, -s01 * inv_det, -s10 * inv_det, s00 * inv_det];
                    if !inv.iter().all(|v| v.is_finite()) {
                        return Err(singular_line("line pentadiagonal preconditioner", line));
                    }
                    s2_inv[line] = inv;
                }
            }
        }
        self.ready = true;
        Ok(())
    }
}

impl Preconditioner for LinePentadiagonalPreconditioner {
    fn dimension(&self) -> usize {
        self.n
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.n || y.len() != self.n {
            return Err(CoreError::Dimension(
                "line pentadiagonal preconditioner/state length mismatch".into(),
            ));
        }
        if !self.ready {
            return Err(CoreError::LinearSolve(
                "line pentadiagonal preconditioner has no factors".into(),
            ));
        }
        let m = self.layout.length;
        let count = self.layout.count;
        match &self.storage {
            PentaStorage::SmallDense {
                dense_lu,
                dense_piv,
                ..
            } => {
                let mm = m * m;
                for line in 0..count {
                    let lu = &dense_lu[line * mm..(line + 1) * mm];
                    let piv = &dense_piv[line * m..(line + 1) * m];
                    let mut rhs = [0.0f64; 5];
                    for (dst, &pr) in rhs.iter_mut().zip(piv) {
                        *dst = x[self.layout.index(line, pr)];
                    }
                    for i in 1..m {
                        let mut sum = rhs[i];
                        for j in 0..i {
                            sum -= lu[i * m + j] * rhs[j];
                        }
                        rhs[i] = sum;
                    }
                    for i in (0..m).rev() {
                        let mut sum = rhs[i];
                        for j in (i + 1)..m {
                            sum -= lu[i * m + j] * rhs[j];
                        }
                        rhs[i] = sum / lu[i * m + i];
                    }
                    for (r, &val) in rhs.iter().enumerate().take(m) {
                        y[self.layout.index(line, r)] = val;
                    }
                }
            }
            PentaStorage::BandedNonPeriodic {
                l2,
                l1,
                inv_d,
                u1,
                u2,
                ..
            } => {
                for line in 0..count {
                    let base = line * m;
                    let end = base + m;
                    penta_lu_solve_strided(
                        self.layout,
                        line,
                        PentaFactors {
                            l2: &l2[base..end],
                            l1: &l1[base..end],
                            inv_d: &inv_d[base..end],
                            u1: &u1[base..end],
                            u2: &u2[base..end],
                        },
                        x,
                        y,
                    );
                }
            }
            PentaStorage::Bordered2Periodic {
                k,
                l2,
                l1,
                inv_d,
                u1,
                u2,
                z0,
                z1,
                v_vals,
                s2_inv,
                ..
            } => {
                let kk = *k;
                for line in 0..count {
                    let base = line * kk;
                    let end = base + kk;
                    penta_lu_solve_strided(
                        self.layout,
                        line,
                        PentaFactors {
                            l2: &l2[base..end],
                            l1: &l1[base..end],
                            inv_d: &inv_d[base..end],
                            u1: &u1[base..end],
                            u2: &u2[base..end],
                        },
                        x,
                        y,
                    );
                    let i0 = self.layout.index(line, 0);
                    let i1 = self.layout.index(line, 1);
                    let ikm2 = self.layout.index(line, kk - 2);
                    let ikm1 = self.layout.index(line, kk - 1);
                    let ik = self.layout.index(line, kk);
                    let ik1 = self.layout.index(line, kk + 1);
                    let vv = v_vals[line];
                    let g0 = x[ik] - (vv[0] * y[i0] + vv[1] * y[ikm2] + vv[2] * y[ikm1]);
                    let g1 = x[ik1] - (vv[3] * y[i0] + vv[4] * y[i1] + vv[5] * y[ikm1]);
                    let inv = s2_inv[line];
                    let yk = inv[0] * g0 + inv[1] * g1;
                    let yk1 = inv[2] * g0 + inv[3] * g1;
                    y[ik] = yk;
                    y[ik1] = yk1;
                    let z0_slice = &z0[base..end];
                    let z1_slice = &z1[base..end];
                    for (p, (&z0p, &z1p)) in z0_slice.iter().zip(z1_slice).enumerate() {
                        let idx = self.layout.index(line, p);
                        y[idx] -= z0p * yk + z1p * yk1;
                    }
                }
            }
        }
        Ok(())
    }

    fn side(&self) -> PreconditionerSide {
        PreconditionerSide::Right
    }
}

/// Auxiliary radius-1 conductance line preconditioner that is mathematically guaranteed to be
/// `W`-self-adjoint, strictly diagonally dominant, and strictly `W`-SPD for every `shift > 0`.
///
/// Unlike a naive tridiagonal truncation of a radius-2 stencil (which drops positive `i +/- 2`
/// entries and becomes indefinite for `shift < D / (6 h^2)`), this preconditioner builds an exact
/// positive-conductance radius-1 tridiagonal (or cyclic-tridiagonal) operator in the **exact same
/// quadrature weights `W`** as the radius-2 operator. On periodic/Neumann 1D lines the
/// preconditioned condition number is uniformly bounded by `4/3`.
///
/// Allocates all buffers once at construction; [`Self::update`] and [`Preconditioner::apply`]
/// perform zero heap allocations.
#[derive(Clone, Debug)]
pub struct LineLowOrderSpdPreconditioner {
    layout: LineLayout,
    n: usize,
    cyclic: bool,
    /// Nonnegative `-L_aux_diag + extra_other_axis_diag` per line-local entry `(line * m + p)`.
    diag_base: Vec<f64>,
    /// Nonpositive subdiagonal `M[p, p-1]` (for `p == 0 && cyclic`: corner `M[0, m-1]`).
    sub_base: Vec<f64>,
    /// Nonpositive superdiagonal `M[p, p+1]` (for `p == m-1 && cyclic`: corner `M[m-1, 0]`).
    sup_base: Vec<f64>,
    /// Thomas factor buffers (size `count * k` where `k = m - 1` if cyclic else `m`).
    inv_piv: Vec<f64>,
    upper: Vec<f64>,
    /// Bordered-1 Schur complement solve vector `z = B^{-1} u` (length `count * (m - 1)` if cyclic).
    z: Vec<f64>,
    /// Inverse scalar Schur complement `1 / s1` per line (length `count` if cyclic).
    inv_s1: Vec<f64>,
    ready: bool,
}

#[derive(Clone, Debug)]
struct AuxAxis1d {
    diag_pos: Vec<f64>,
    sub_neg: Vec<f64>,
    sup_neg: Vec<f64>,
}

impl AuxAxis1d {
    fn from_r2_axis(axis: &AxisOperator1d) -> Self {
        let m = axis.len();
        let rate = axis.rate();
        let w_rel = axis.relative_weights();
        let bc = axis.boundary();
        let mut diag_pos = vec![0.0; m];
        let mut sub_neg = vec![0.0; m];
        let mut sup_neg = vec![0.0; m];

        for p in 0..m {
            let scale = rate / w_rel[p];
            let mut s_diag = 0.0;
            if p > 0 {
                sub_neg[p] -= scale;
                s_diag += scale;
            } else {
                match bc {
                    Boundary::Periodic => {
                        if m == 2 {
                            // Folded 2-cell periodic wrap merges into the sole neighbor (col 1).
                            sup_neg[0] -= scale;
                        } else {
                            sub_neg[0] -= scale;
                        }
                        s_diag += scale;
                    }
                    Boundary::NeumannZero => {}
                    Boundary::DirichletZero => {
                        s_diag += 2.0 * scale;
                    }
                }
            }
            if p + 1 < m {
                sup_neg[p] -= scale;
                s_diag += scale;
            } else {
                match bc {
                    Boundary::Periodic => {
                        if m == 2 {
                            sub_neg[1] -= scale;
                        } else {
                            sup_neg[m - 1] -= scale;
                        }
                        s_diag += scale;
                    }
                    Boundary::NeumannZero => {}
                    Boundary::DirichletZero => {
                        s_diag += 2.0 * scale;
                    }
                }
            }
            diag_pos[p] = s_diag;
        }
        Self {
            diag_pos,
            sub_neg,
            sup_neg,
        }
    }
}

impl LineLowOrderSpdPreconditioner {
    fn from_bases(
        layout: LineLayout,
        diag_base: Vec<f64>,
        sub_base: Vec<f64>,
        sup_base: Vec<f64>,
    ) -> Self {
        let m = layout.length;
        let n = layout.count * m;
        let cyclic = layout.periodic && m >= 3;
        let k = if cyclic { m - 1 } else { m };
        let total_k = layout.count * k;
        Self {
            layout,
            n,
            cyclic,
            diag_base,
            sub_base,
            sup_base,
            inv_piv: vec![0.0; total_k],
            upper: vec![0.0; total_k],
            z: if cyclic {
                vec![0.0; total_k]
            } else {
                Vec::new()
            },
            inv_s1: if cyclic {
                vec![0.0; layout.count]
            } else {
                Vec::new()
            },
            ready: false,
        }
    }

    fn build_cartesian_species(
        grid: &CartesianGrid,
        species_diffusivities: &[&[f64]],
        axis: usize,
        small_n_policy: DirichletSmallNPolicy,
    ) -> CoreResult<Self> {
        let dims = grid.dims();
        if axis >= dims {
            return Err(invalid(
                "preconditioner axis exceeds Cartesian grid dimensions",
            ));
        }
        let species = species_diffusivities.len();
        let mut aux_per_species: Vec<Vec<AuxAxis1d>> = Vec::with_capacity(species);
        for diffs in species_diffusivities {
            if diffs.len() != dims {
                return Err(invalid("one diffusivity per Cartesian axis is required"));
            }
            let mut axes = Vec::with_capacity(dims);
            for a in 0..dims {
                let r2_axis = AxisOperator1d::new(
                    grid.cells()[a],
                    grid.lengths()[a],
                    diffs[a],
                    grid.boundaries()[a],
                    small_n_policy,
                )?;
                axes.push(AuxAxis1d::from_r2_axis(&r2_axis));
            }
            aux_per_species.push(axes);
        }

        let layout = grid.lines(species)[axis];
        let m = layout.length;
        let n = layout.count * m;
        let mut diag_base = vec![0.0; n];
        let mut sub_base = vec![0.0; n];
        let mut sup_base = vec![0.0; n];

        for line in 0..layout.count {
            let s = line % species;
            let axes = &aux_per_species[s];
            let base = line * m;
            for p in 0..m {
                let idx = layout.index(line, p);
                let cell = idx / species;
                let coords = grid.coordinates(cell);
                let mut d_val = axes[axis].diag_pos[p];
                for (b, other_axis) in axes.iter().enumerate() {
                    if b != axis {
                        d_val += other_axis.diag_pos[coords[b]];
                    }
                }
                diag_base[base + p] = d_val;
                sub_base[base + p] = axes[axis].sub_neg[p];
                sup_base[base + p] = axes[axis].sup_neg[p];
            }
        }
        Ok(Self::from_bases(layout, diag_base, sub_base, sup_base))
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 line preconditioner for a Cartesian
    /// grid with per-axis diffusivities and the exact same SBP weights along `axis`.
    pub fn for_cartesian(
        grid: &CartesianGrid,
        diffusivity: &[f64],
        axis: usize,
        small_n_policy: DirichletSmallNPolicy,
    ) -> CoreResult<Self> {
        Self::build_cartesian_species(grid, &[diffusivity], axis, small_n_policy)
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 line preconditioner for a
    /// [`CartesianLaplacian4Sbp`] operator along `axis`.
    pub fn for_cartesian_op(op: &CartesianLaplacian4Sbp, axis: usize) -> CoreResult<Self> {
        let dims = op.grid().dims();
        if axis >= dims {
            return Err(invalid(
                "preconditioner axis exceeds Cartesian grid dimensions",
            ));
        }
        let axes: Vec<AuxAxis1d> = op.axes().iter().map(AuxAxis1d::from_r2_axis).collect();
        let layout = op.grid().lines(1)[axis];
        let m = layout.length;
        let n = layout.count * m;
        let mut diag_base = vec![0.0; n];
        let mut sub_base = vec![0.0; n];
        let mut sup_base = vec![0.0; n];
        for line in 0..layout.count {
            let base = line * m;
            for p in 0..m {
                let cell = layout.index(line, p);
                let coords = op.grid().coordinates(cell);
                let mut d_val = axes[axis].diag_pos[p];
                for (b, other_axis) in axes.iter().enumerate() {
                    if b != axis {
                        d_val += other_axis.diag_pos[coords[b]];
                    }
                }
                diag_base[base + p] = d_val;
                sub_base[base + p] = axes[axis].sub_neg[p];
                sup_base[base + p] = axes[axis].sup_neg[p];
            }
        }
        Ok(Self::from_bases(layout, diag_base, sub_base, sup_base))
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 diffusion line preconditioner for an
    /// [`AllenCahn4Sbp`] operator along `axis`.
    pub fn for_allen_cahn_4sbp(op: &AllenCahn4Sbp, axis: usize) -> CoreResult<Self> {
        let d = [op.diffusivity(); 3];
        Self::for_cartesian(op.grid(), &d[..op.grid().dims()], axis, op.small_n_policy())
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 diffusion line preconditioner for a
    /// [`GrayScott4Sbp`] operator along `axis`.
    pub fn for_gray_scott_4sbp(op: &GrayScott4Sbp, axis: usize) -> CoreResult<Self> {
        let dims = op.grid().dims();
        let [du, dv] = op.diffusivity();
        let du_arr = [du; 3];
        let dv_arr = [dv; 3];
        Self::build_cartesian_species(
            op.grid(),
            &[&du_arr[..dims], &dv_arr[..dims]],
            axis,
            op.small_n_policy(),
        )
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 diffusion line preconditioner for a
    /// [`Brusselator4Sbp`] operator along `axis`.
    pub fn for_brusselator_4sbp(op: &Brusselator4Sbp, axis: usize) -> CoreResult<Self> {
        let dims = op.grid().dims();
        let [du, dv] = op.diffusivity();
        let du_arr = [du; 3];
        let dv_arr = [dv; 3];
        Self::build_cartesian_species(
            op.grid(),
            &[&du_arr[..dims], &dv_arr[..dims]],
            axis,
            op.small_n_policy(),
        )
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 line preconditioner for a
    /// [`SphereGrid`] (`axis = 0` longitude lines, `axis = 1` colatitude lines).
    pub fn for_sphere(grid: &SphereGrid, diffusivity: f64, axis: usize) -> CoreResult<Self> {
        if !diffusivity.is_finite() || diffusivity < 0.0 {
            return Err(invalid("sphere diffusivity must be finite and nonnegative"));
        }
        if axis > 1 {
            return Err(invalid("sphere preconditioner axis must be 0 or 1"));
        }
        let nt = grid.rings();
        let np = grid.longitudes();
        let dt = grid.dtheta();
        let dp = grid.dphi();
        let radius = grid.radius();

        let mut north_aux = vec![0.0; nt];
        let mut south_aux = vec![0.0; nt];
        let mut az_aux = vec![0.0; nt];
        for i in 0..nt {
            let area = grid.ring_area(i);
            let sin_mid = ((i as f64 + 0.5) * dt).sin();
            if i > 0 {
                north_aux[i] = diffusivity * ((i as f64 * dt).sin() * dp / dt) / area;
            }
            if i + 1 < nt {
                south_aux[i] = diffusivity * (((i + 1) as f64 * dt).sin() * dp / dt) / area;
            }
            az_aux[i] = diffusivity / ((radius * radius) * (sin_mid * sin_mid) * (dp * dp));
            if [north_aux[i], south_aux[i], az_aux[i]]
                .iter()
                .any(|v| !v.is_finite())
            {
                return Err(invalid(
                    "sphere low-order SPD preconditioner rate is outside binary64 range",
                ));
            }
        }

        let layout = grid.lines()[axis];
        let m = layout.length;
        let n = layout.count * m;
        let mut diag_base = vec![0.0; n];
        let mut sub_base = vec![0.0; n];
        let mut sup_base = vec![0.0; n];

        if axis == 0 {
            // Longitude lines: line = ring, p = longitude index in 0..np.
            for ring in 0..nt {
                let base = ring * np;
                let az = az_aux[ring];
                let extra = north_aux[ring] + south_aux[ring];
                if np == 2 {
                    diag_base[base] = 2.0 * az + extra;
                    sup_base[base] = -2.0 * az;
                    diag_base[base + 1] = 2.0 * az + extra;
                    sub_base[base + 1] = -2.0 * az;
                } else {
                    diag_base[base..base + np].fill(2.0 * az + extra);
                    sub_base[base..base + np].fill(-az);
                    sup_base[base..base + np].fill(-az);
                }
            }
        } else {
            // Colatitude lines: line = longitude, p = ring index in 0..nt.
            for lon in 0..np {
                let base = lon * nt;
                for ring in 0..nt {
                    let extra = 2.0 * az_aux[ring];
                    diag_base[base + ring] = north_aux[ring] + south_aux[ring] + extra;
                    if ring > 0 {
                        sub_base[base + ring] = -north_aux[ring];
                    }
                    if ring + 1 < nt {
                        sup_base[base + ring] = -south_aux[ring];
                    }
                }
            }
        }

        Ok(Self::from_bases(layout, diag_base, sub_base, sup_base))
    }

    /// Constructs the guaranteed-`W`-SPD auxiliary radius-1 line preconditioner for a
    /// [`SphereLaplacian4Fv`] operator along `axis` (`0` = longitude, `1` = colatitude).
    pub fn for_sphere_op(op: &SphereLaplacian4Fv, axis: usize) -> CoreResult<Self> {
        Self::for_sphere(op.grid(), op.diffusivity(), axis)
    }

    /// The line layout inverted by this preconditioner.
    pub fn layout(&self) -> LineLayout {
        self.layout
    }

    /// Factors the strictly `W`-SPD auxiliary tridiagonal / cyclic-tridiagonal lines for
    /// `shift > 0`. Zero heap allocations.
    pub fn update(&mut self, shift: f64) -> CoreResult<()> {
        self.ready = false;
        if !shift.is_finite() || shift <= 0.0 {
            return Err(CoreError::InvalidInput(
                "low-order SPD line preconditioner shift must be finite and positive".into(),
            ));
        }
        let m = self.layout.length;
        let count = self.layout.count;
        let k = if self.cyclic { m - 1 } else { m };

        for line in 0..count {
            let src_base = line * m;
            let fac_base = line * k;
            let mut prev_u = 0.0;
            for p in 0..k {
                let b = shift + self.diag_base[src_base + p];
                let a = if p == 0 {
                    0.0
                } else {
                    self.sub_base[src_base + p]
                };
                let c = if p + 1 == k {
                    0.0
                } else {
                    self.sup_base[src_base + p]
                };
                let pivot = b - a * prev_u;
                if !(pivot.is_finite() && pivot > 0.0) {
                    return Err(singular_line("line low-order SPD preconditioner", line));
                }
                let inv = 1.0 / pivot;
                let u = c * inv;
                if !(inv.is_finite() && u.is_finite()) {
                    return Err(singular_line("line low-order SPD preconditioner", line));
                }
                self.inv_piv[fac_base + p] = inv;
                self.upper[fac_base + p] = u;
                prev_u = u;
            }
            if self.cyclic {
                // Bordered-1 Schur complement: solve B z = u where u[0] = M[0, k], u[k-1] = M[k-1, k].
                let u0 = self.sub_base[src_base];
                let ukm1 = self.sup_base[src_base + k - 1];
                let z_slice = &mut self.z[fac_base..fac_base + k];
                let inv_slice = &self.inv_piv[fac_base..fac_base + k];
                let up_slice = &self.upper[fac_base..fac_base + k];
                let mut last = u0 * inv_slice[0];
                z_slice[0] = last;
                for p in 1..k {
                    let rhs = if p + 1 == k { ukm1 } else { 0.0 };
                    last = (rhs - self.sub_base[src_base + p] * last) * inv_slice[p];
                    z_slice[p] = last;
                }
                for p in (0..k - 1).rev() {
                    z_slice[p] -= up_slice[p] * z_slice[p + 1];
                }
                let v0 = self.sup_base[src_base + k];
                let vkm1 = self.sub_base[src_base + k];
                let s1 = (shift + self.diag_base[src_base + k])
                    - (v0 * z_slice[0] + vkm1 * z_slice[k - 1]);
                let inv_s1 = 1.0 / s1;
                if !(s1.is_finite() && s1 > 0.0 && inv_s1.is_finite()) {
                    return Err(singular_line("line low-order SPD preconditioner", line));
                }
                self.inv_s1[line] = inv_s1;
            }
        }
        self.ready = true;
        Ok(())
    }
}

impl Preconditioner for LineLowOrderSpdPreconditioner {
    fn dimension(&self) -> usize {
        self.n
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) -> CoreResult<()> {
        if x.len() != self.n || y.len() != self.n {
            return Err(CoreError::Dimension(
                "line low-order SPD preconditioner/state length mismatch".into(),
            ));
        }
        if !self.ready {
            return Err(CoreError::LinearSolve(
                "line low-order SPD preconditioner has no factors".into(),
            ));
        }
        let m = self.layout.length;
        let k = if self.cyclic { m - 1 } else { m };
        for line in 0..self.layout.count {
            let src_base = line * m;
            let fac_base = line * k;
            let mut last = 0.0;
            for p in 0..k {
                let idx = self.layout.index(line, p);
                let a = if p == 0 {
                    0.0
                } else {
                    self.sub_base[src_base + p]
                };
                last = (x[idx] - a * last) * self.inv_piv[fac_base + p];
                y[idx] = last;
            }
            for p in (0..k - 1).rev() {
                let idx = self.layout.index(line, p);
                let next_idx = self.layout.index(line, p + 1);
                y[idx] -= self.upper[fac_base + p] * y[next_idx];
            }
            if self.cyclic {
                let i0 = self.layout.index(line, 0);
                let ikm1 = self.layout.index(line, k - 1);
                let ik = self.layout.index(line, k);
                let v0 = self.sup_base[src_base + k];
                let vkm1 = self.sub_base[src_base + k];
                let yk = (x[ik] - (v0 * y[i0] + vkm1 * y[ikm1])) * self.inv_s1[line];
                y[ik] = yk;
                let z_slice = &self.z[fac_base..fac_base + k];
                for (p, &zp) in z_slice.iter().enumerate() {
                    let idx = self.layout.index(line, p);
                    y[idx] -= zp * yk;
                }
            }
        }
        Ok(())
    }

    fn side(&self) -> PreconditionerSide {
        PreconditionerSide::Right
    }
}

#[derive(Clone, Debug)]
enum StageLineBackend {
    Pentadiagonal {
        pc: Box<LinePentadiagonalPreconditioner>,
        cached_jacobian: Vec<f64>,
    },
    LowOrderSpd {
        pc: LineLowOrderSpdPreconditioner,
    },
}

/// [`StagePreconditioner`] adapter wrapping either [`LinePentadiagonalPreconditioner`] or
/// [`LineLowOrderSpdPreconditioner`] for preconditioned matrix-free RODAS5P stage solves.
///
/// For nonlinear operators, the pentadiagonal variant evaluates and caches the CSC Jacobian once
/// at `(t_ref, y_ref)` at construction; for linear operators the cached CSC Jacobian is exact
/// everywhere. Both [`StagePreconditioner::prepare`] and [`StagePreconditioner::apply`] allocate
/// zero heap memory.
#[derive(Clone, Debug)]
pub struct MolLineStagePreconditioner {
    backend: StageLineBackend,
    scratch: Vec<f64>,
    dimension: usize,
    prepared: bool,
}

impl MolLineStagePreconditioner {
    /// Builds a pentadiagonal [`StagePreconditioner`] by evaluating `op`'s CSC Jacobian once at
    /// `(t_ref, y_ref)` along `axis`.
    pub fn pentadiagonal(
        op: &dyn MolOperator,
        axis: usize,
        t_ref: f64,
        y_ref: &[f64],
    ) -> CoreResult<Self> {
        let n = op.dimension();
        check_len(n, y_ref.len(), "stage preconditioner reference state")?;
        let pc = LinePentadiagonalPreconditioner::new(op.structure(), axis)?;
        let mut cached_jacobian = vec![0.0; op.structure().pattern().nnz()];
        op.jacobian_values_into(t_ref, y_ref, &mut cached_jacobian)?;
        Ok(Self {
            backend: StageLineBackend::Pentadiagonal {
                pc: Box::new(pc),
                cached_jacobian,
            },
            scratch: vec![0.0; n],
            dimension: n,
            prepared: false,
        })
    }

    /// Convenience constructor for a linear [`MolOperator`] evaluated at `(0.0, 0)`.
    pub fn pentadiagonal_linear(op: &dyn MolOperator, axis: usize) -> CoreResult<Self> {
        let zero = vec![0.0; op.dimension()];
        Self::pentadiagonal(op, axis, 0.0, &zero)
    }

    /// Wraps a [`LineLowOrderSpdPreconditioner`] as a [`StagePreconditioner`].
    pub fn low_order_spd(pc: LineLowOrderSpdPreconditioner) -> Self {
        let n = pc.dimension();
        Self {
            backend: StageLineBackend::LowOrderSpd { pc },
            scratch: vec![0.0; n],
            dimension: n,
            prepared: false,
        }
    }
}

impl StagePreconditioner for MolLineStagePreconditioner {
    fn dimension(&self) -> usize {
        self.dimension
    }

    fn id(&self) -> &'static str {
        match self.backend {
            StageLineBackend::Pentadiagonal { .. } => LINE_PENTA_STAGE_PRECONDITIONER_ID,
            StageLineBackend::LowOrderSpd { .. } => LINE_LOW_ORDER_SPD_STAGE_PRECONDITIONER_ID,
        }
    }

    fn prepare(&mut self, shift: f64) -> CoreResult<()> {
        self.prepared = false;
        match &mut self.backend {
            StageLineBackend::Pentadiagonal {
                pc,
                cached_jacobian,
            } => pc.update_from_values(cached_jacobian, shift)?,
            StageLineBackend::LowOrderSpd { pc } => pc.update(shift)?,
        }
        self.prepared = true;
        Ok(())
    }

    fn apply(&mut self, x: &mut [f64]) -> CoreResult<()> {
        if !self.prepared {
            return Err(CoreError::LinearSolve(
                "MOL line stage preconditioner applied before prepare".into(),
            ));
        }
        if x.len() != self.dimension {
            return Err(CoreError::Dimension(
                "MOL line stage preconditioner/state length mismatch".into(),
            ));
        }
        self.scratch.copy_from_slice(x);
        match &self.backend {
            StageLineBackend::Pentadiagonal { pc, .. } => pc.apply(&self.scratch, x),
            StageLineBackend::LowOrderSpd { pc } => pc.apply(&self.scratch, x),
        }
    }

    fn fork(&self) -> Box<dyn StagePreconditioner> {
        Box::new(self.clone())
    }
}
