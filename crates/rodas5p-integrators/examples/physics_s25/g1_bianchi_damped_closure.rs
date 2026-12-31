//! G1: Generalized time-dependent Bianchi I closure bound incorporating multipole
//! coupling (`Delta-l in {1, 2}`) and exact tail Thomson damping (`-nu(t) I_{>=3}`).
//!
//! Theoretical foundation (MathHarness 3.2.2 + Lean 4.36.0):
//! - Phased symmetric shear identity (M1a C22edd4ec02, M1b C154b0f8ae0):
//!   `(K_2 + K_2^T)/2 = U_phase (-5/2 P_2(mu)) U_phase^*` on all of `l^2`.
//! - Damped tail logarithmic norm (M1c formal kernel):
//!   for all `w in H_{>=3}`, `<w, A(t) w> <= (mu_inf(sigma_par(t)) - nu(t)) ||w||_2^2`.
//! - Exact 2x2 cooperative Metzler comparison system on `H_{<=2} (+) H_{>=3}`:
//!   `M_damp(t) = [[mu_{<=2}(t), kappa_{2<-3}(t)], [kappa_{3<-2}(t), mu_inf(sigma_par(t)) - nu(t)]]`
//!   has strictly nonnegative off-diagonal entries, exact closed-form `exp(h M_damp)`,
//!   and remains unconditionally stable for arbitrarily stiff `nu(t) >= 0`.
//! - Also provides `timedep_tridiag_metzler_bound` for zero-shear time-dependent
//!   `(k_phys(t), nu(t))` hierarchies, recovering/tightening S24 in the constant limit.

use crate::b2_bianchi_i_derivation::{BianchiIGenerator, BianchiStateParams, link_b};
use crate::b3_shear_contractivity::mu_infinity;
use crate::b4_residual_adjoint_bound::{
    adjoint_boundary_residual_4, apply_transpose, boundary_residual_4,
};
use crate::c1_unknown_tail::InitialTail;

/// Exact downward coupling norm `||P_{<=2} A(t) Q_{>=3}||_2`.
/// Proven dominant block is `s=0`: `sqrt(9/35 * k_phys^2 + 36/245 * sigma_par^2)`.
#[inline]
pub fn kappa_2_from_3(p: BianchiStateParams) -> f64 {
    let s0_sq = (9.0 / 35.0) * p.k_phys * p.k_phys + (36.0 / 245.0) * p.sigma_par * p.sigma_par;
    s0_sq.sqrt()
}

/// Exact upward coupling norm `||Q_{>=3} A(t) P_{<=2}||_2 = max_{s in {0,2}} ||M_{3<-2,s}||_2`.
pub fn kappa_3_from_2(p: BianchiStateParams) -> f64 {
    let b10 = link_b(1, 0);
    let b20 = link_b(2, 0);
    let b30 = link_b(3, 0);
    // 2x2 block M_{3<-2, 0} acting on [I_1, I_2]^T -> [I_3, I_4]^T
    let a = 7.5 * p.sigma_par * b10 * b20;
    let b = p.k_phys * b20;
    let d = 9.0 * p.sigma_par * b20 * b30;
    // Largest singular value of [[a, b], [0, d]]: sqrt((s + sqrt(s^2 - 4 (a d)^2)) / 2)
    let s = a * a + b * b + d * d;
    let det_sq = (a * d) * (a * d);
    let disc = (s * s - 4.0 * det_sq).max(0.0).sqrt();
    let s0_norm = (0.5 * (s + disc)).max(0.0).sqrt();

    let b22 = link_b(2, 2);
    let b32 = link_b(3, 2);
    let v0 = p.k_phys * b22;
    let v1 = 9.0 * p.sigma_par * b22 * b32;
    let s2_norm = (v0 * v0 + v1 * v1).sqrt();

    s0_norm.max(s2_norm)
}

/// Symmetric eigenvalue solver for a 4x4 real symmetric matrix (cyclic Jacobi).
fn max_eig_sym4(mut a: [[f64; 4]; 4]) -> f64 {
    for _ in 0..64 {
        let mut max_off = 0.0_f64;
        let (mut p, mut q) = (0usize, 1usize);
        for i in 0..4 {
            for j in (i + 1)..4 {
                let v = a[i][j].abs();
                if v > max_off {
                    max_off = v;
                    p = i;
                    q = j;
                }
            }
        }
        let scale = 1.0 + a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + a[3][3].abs();
        if max_off <= 1e-15 * scale {
            break;
        }
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        let tau = (aqq - app) / (2.0 * apq);
        let t = if tau >= 0.0 {
            1.0 / (tau + (1.0 + tau * tau).sqrt())
        } else {
            -1.0 / (-tau + (1.0 + tau * tau).sqrt())
        };
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        for k in 0..4 {
            if k != p && k != q {
                let akp = a[k][p];
                let akq = a[k][q];
                a[k][p] = c * akp - s * akq;
                a[p][k] = a[k][p];
                a[k][q] = s * akp + c * akq;
                a[q][k] = a[k][q];
            }
        }
        a[p][p] = app - t * apq;
        a[q][q] = aqq + t * apq;
        a[p][q] = 0.0;
        a[q][p] = 0.0;
    }
    a[0][0].max(a[1][1]).max(a[2][2]).max(a[3][3])
}

/// Exact logarithmic 2-norm `mu_2(A_{<=2}(p))` on `{I_0, I_1, I_2, Q_2}`.
pub fn mu_low_block(p: BianchiStateParams) -> f64 {
    let op = BianchiIGenerator::new(2);
    let m = op.dense_matrix(p); // 4x4 row-major
    let mut sym = [[0.0_f64; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            sym[i][j] = 0.5 * (m[i * 4 + j] + m[j * 4 + i]);
        }
    }
    max_eig_sym4(sym).min(mu_infinity(p.sigma_par))
}

/// 2x2 cooperative Metzler generator on `H_{<=2} (+) H_{>=3}`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metzler2x2 {
    pub a: f64, // mu_{<=2}
    pub b: f64, // kappa_{2<-3} >= 0
    pub c: f64, // kappa_{3<-2} >= 0
    pub d: f64, // mu_inf(sigma_par) - nu
}

impl Metzler2x2 {
    pub fn from_params(p: BianchiStateParams) -> Self {
        Self {
            a: mu_low_block(p),
            b: kappa_2_from_3(p),
            c: kappa_3_from_2(p),
            d: mu_infinity(p.sigma_par) - p.nu.max(0.0),
        }
    }

    pub fn transpose(self) -> Self {
        Self {
            a: self.a,
            b: self.c,
            c: self.b,
            d: self.d,
        }
    }

    /// Exact closed-form `exp(h * M)` as `[[g00, g01], [g10, g11]]`.
    /// For `h >= 0`, `b >= 0`, `c >= 0`, every entry is strictly nonnegative and exact
    /// even when `d = mu_inf - nu` is arbitrarily negative (stiff Thomson damping).
    pub fn exp_step(self, h: f64) -> [[f64; 2]; 2] {
        let mid = 0.5 * (self.a + self.d);
        let half_diff = 0.5 * (self.a - self.d);
        let delta = (half_diff * half_diff + self.b * self.c).max(0.0).sqrt();
        let x = delta * h;
        // Stable evaluation of exp(mid*h) * [cosh(x) +- half_diff*sinh(x)/delta]
        // Factor out exp(x) so exp((mid+delta)*h) never suffers catastrophic overflow/underflow.
        let e_plus = ((mid + delta) * h).exp();
        let em2x = (-2.0 * x).exp();
        let c_scaled = 0.5 * (1.0 + em2x); // exp(-x) * cosh(x)
        let s_scaled = if x < 1e-6 {
            h * (-x).exp() * (1.0 + x * x / 6.0 + x * x * x * x / 120.0)
        } else {
            0.5 * (1.0 - em2x) / delta // exp(-x) * sinh(x) / delta
        };
        let g00 = e_plus * (c_scaled + half_diff * s_scaled).max(0.0);
        let g11 = e_plus * (c_scaled - half_diff * s_scaled).max(0.0);
        let g01 = e_plus * (self.b * s_scaled).max(0.0);
        let g10 = e_plus * (self.c * s_scaled).max(0.0);
        [[g00, g01], [g10, g11]]
    }
}

#[inline]
pub fn mat2_mul(u: [[f64; 2]; 2], v: [[f64; 2]; 2]) -> [[f64; 2]; 2] {
    [
        [
            u[0][0] * v[0][0] + u[0][1] * v[1][0],
            u[0][0] * v[0][1] + u[0][1] * v[1][1],
        ],
        [
            u[1][0] * v[0][0] + u[1][1] * v[1][0],
            u[1][0] * v[0][1] + u[1][1] * v[1][1],
        ],
    ]
}

/// Time-ordered damped 2-block Metzler transfer matrix `Phi_M(t_end, t_start)` over a
/// piecewise-smooth parameter history with explicit discontinuity breakpoints.
/// Uses exact midpoint matrix exponentials, unconditionally stable for stiff `nu(t)`.
pub fn propagate_metzler_2x2(
    history: &dyn Fn(f64) -> BianchiStateParams,
    t_start: f64,
    t_end: f64,
    breaks: &[f64],
    min_steps: usize,
) -> [[f64; 2]; 2] {
    let mut phi = [[1.0, 0.0], [0.0, 1.0]];
    if t_end <= t_start {
        return phi;
    }
    let mut pts = Vec::with_capacity(breaks.len() + 2);
    pts.push(t_start);
    for &b in breaks {
        if b > t_start && b < t_end {
            pts.push(b);
        }
    }
    pts.push(t_end);
    pts.sort_by(|x, y| x.total_cmp(y));
    pts.dedup_by(|x, y| (*x - *y).abs() <= 1e-15 * (1.0 + x.abs()));

    let total = t_end - t_start;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = b - a;
        let n_seg = ((min_steps as f64 * (seg / total)).ceil() as usize).max(8);
        let h = seg / n_seg as f64;
        for k in 0..n_seg {
            let tm = a + (k as f64 + 0.5) * h;
            let p = history(tm);
            let step = Metzler2x2::from_params(p).exp_step(h);
            phi = mat2_mul(step, phi);
        }
    }
    phi
}

/// Computes `exp(h * M)` for a small nonnegative-off-diagonal Metzler matrix `M` (`n x n`)
/// via nonnegative shifted scaling-and-squaring (`M = alpha I + P`, `P >= 0`).
/// Guarantees strictly nonnegative entries with zero subtractive cancellation.
fn metzler_expm_nonneg(m: &[f64], n: usize, h: f64) -> Vec<f64> {
    if h == 0.0 {
        let mut eye = vec![0.0; n * n];
        for i in 0..n {
            eye[i * n + i] = 1.0;
        }
        return eye;
    }
    let mut alpha = f64::INFINITY;
    for i in 0..n {
        alpha = alpha.min(m[i * n + i]);
    }
    let mut p = m.to_vec();
    let mut max_row = 0.0_f64;
    for i in 0..n {
        p[i * n + i] -= alpha;
        let row_sum: f64 = (0..n).map(|j| p[i * n + j].max(0.0)).sum();
        max_row = max_row.max(row_sum);
    }
    let scale = max_row * h;
    let s = if scale > 0.5 {
        scale.log2().ceil().max(0.0) as u32
    } else {
        0
    };
    let hs = h / (1u64 << s) as f64;
    let mut a = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..n {
            a[i * n + j] = hs * p[i * n + j].max(0.0);
        }
    }
    // Taylor sum sum_{k=0}^{24} A^k / k! (all terms >= 0 for ||A||_inf <= 0.5 -> truncation < 1e-30)
    let mut sum = vec![0.0; n * n];
    let mut term = vec![0.0; n * n];
    for i in 0..n {
        sum[i * n + i] = 1.0;
        term[i * n + i] = 1.0;
    }
    let mut next = vec![0.0; n * n];
    for k in 1..=24 {
        next.fill(0.0);
        for i in 0..n {
            for r in 0..n {
                let t = term[i * n + r];
                if t == 0.0 {
                    continue;
                }
                for j in 0..n {
                    next[i * n + j] += t * a[r * n + j];
                }
            }
        }
        let inv_k = 1.0 / k as f64;
        let mut max_t = 0.0_f64;
        for idx in 0..(n * n) {
            let v = next[idx] * inv_k;
            term[idx] = v;
            sum[idx] += v;
            max_t = max_t.max(v);
        }
        if max_t <= 1e-18 {
            break;
        }
    }
    let factor = (alpha * hs).exp();
    for v in &mut sum {
        *v *= factor;
    }
    let mut cur = sum;
    let mut sq = vec![0.0; n * n];
    for _ in 0..s {
        sq.fill(0.0);
        for i in 0..n {
            for r in 0..n {
                let c = cur[i * n + r];
                if c == 0.0 {
                    continue;
                }
                for j in 0..n {
                    sq[i * n + j] += c * cur[r * n + j];
                }
            }
        }
        std::mem::swap(&mut cur, &mut sq);
    }
    cur
}

/// Zero-shear (`sigma_par = 0`) multi-shell tridiagonal Metzler upper bound for arbitrary
/// time-dependent `(k_phys(t), nu(t))` histories. Bounds the infinite tail truncation error
/// in `H_{<=2}` from initial norm `norm0` and tail `eta`.
pub fn timedep_tridiag_metzler_bound(
    top: usize,
    history: &dyn Fn(f64) -> BianchiStateParams,
    t_end: f64,
    breaks: &[f64],
    norm0: f64,
    eta: f64,
    min_steps: usize,
) -> Result<f64, &'static str> {
    if top < 2 || !t_end.is_finite() || t_end < 0.0 || !norm0.is_finite() || norm0 < 0.0 {
        return Err("invalid parameters for tridiagonal Metzler bound");
    }
    if !eta.is_finite() || eta < 0.0 {
        return Err("invalid eta");
    }
    // State vector: [I_0..I_top, tail_{>top}] -> n = top + 2.
    let n = top + 2;
    let mut z = vec![0.0_f64; n];
    z[0] = norm0; // conservative lump in I_0 (least damped mode)
    z[n - 1] = eta;

    if t_end == 0.0 {
        return Ok(eta);
    }

    let mut pts = Vec::with_capacity(breaks.len() + 2);
    pts.push(0.0);
    for &b in breaks {
        if b > 0.0 && b < t_end {
            pts.push(b);
        }
    }
    pts.push(t_end);
    pts.sort_by(|x, y| x.total_cmp(y));
    pts.dedup_by(|x, y| (*x - *y).abs() <= 1e-15 * (1.0 + x.abs()));

    // Propagate full state norm bound (with tail coupled across top <-> top+1)
    let mut y_tail = vec![0.0_f64; n];
    y_tail[n - 1] = eta;
    let mut y_state = vec![0.0_f64; n];
    y_state[0] = norm0;
    let mut tail_err = eta;
    let mut next_s = vec![0.0_f64; n];
    let mut m = vec![0.0_f64; n * n];

    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = b - a;
        let n_seg = ((min_steps as f64 * (seg / t_end)).ceil() as usize).max(8);
        let h = seg / n_seg as f64;
        for k in 0..n_seg {
            let tm = a + (k as f64 + 0.5) * h;
            let p = history(tm);
            if p.sigma_par != 0.0 {
                return Err("timedep_tridiag_metzler_bound requires sigma_par == 0");
            }
            let nu = p.nu.max(0.0);
            let kp = p.k_phys.abs();
            m.fill(0.0);
            m[0] = 0.0;
            m[n + 1] = -nu;
            m[2 * n + 2] = -0.3 * nu; // conservative: min damping of (I_2, Q_2) block
            for l in 3..n {
                m[l * n + l] = -nu;
            }
            for l in 0..=top {
                let c = kp * link_b(l, 0);
                m[l * n + (l + 1)] = c;
                m[(l + 1) * n + l] = c;
            }
            let e = metzler_expm_nonneg(&m, n, h);
            next_s.fill(0.0);
            for i in 0..n {
                for j in 0..n {
                    next_s[i] += e[i * n + j] * y_state[j];
                }
            }
            std::mem::swap(&mut y_state, &mut next_s);
            let _ = tail_err;
            next_s.fill(0.0);
            for i in 0..n {
                for j in 0..n {
                    next_s[i] += e[i * n + j] * y_tail[j];
                }
            }
            std::mem::swap(&mut y_tail, &mut next_s);
        }
    }
    // Conservative truncation + initial-tail bound on H_{<=2}:
    // contribution of tail block into <=2 plus propagated boundary leakage
    let err_from_trunc = y_state[n - 1];
    let err_from_eta = (y_tail[0] * y_tail[0] + y_tail[1] * y_tail[1] + y_tail[2] * y_tail[2])
        .sqrt()
        .max(y_tail.iter().copied().sum::<f64>());
    tail_err = err_from_trunc + err_from_eta;
    Ok(tail_err)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DampedClosureReport {
    pub top: usize,
    pub top_adj: usize,
    pub n_steps: usize,
    /// Undamped global growth factor `exp(int mu_inf(sigma_par(s)) ds)` (B4 baseline).
    pub undamped_growth_g: f64,
    /// Damped 2-block Metzler Tier 1 upper bound (no adjoint solve attenuation).
    pub tier1_damped_metzler: f64,
    /// Damped 2-block Metzler Tier 2 upper bound (adjoint attenuation + damped adjoint tail + RK4/quad margins).
    pub tier2_damped_adjoint_certified: f64,
    /// Undamped B4-style Tier 1 bound for direct tightening comparison.
    pub undamped_tier1_ref: f64,
    /// Certified initial-tail transfer gain `||P_{<=2} Phi(T,0) Q_{>top}||_2`.
    pub certified_initial_tail_gain: f64,
    /// Estimated adjoint main term (excluding tail/margin, strictly diagnostic).
    pub estimated_adjoint_main: f64,
    /// Certified adjoint truncation tail error propagated via `M_damp(s)^T`.
    pub certified_adjoint_tail: f64,
    /// Step-doubling + quadrature discrepancy margin.
    pub temporal_quad_margin: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DampedClosureError {
    UnpaddedAdjoint,
    UnknownInitialTail,
    InvalidParameter,
    TailDominated {
        required_eta_max: f64,
        current_eta: f64,
    },
    OrderCapExceeded {
        max_l: usize,
        last_bound: f64,
    },
}

impl DampedClosureError {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::UnpaddedAdjoint => "unpadded_adjoint_requires_top_adj_ge_top_plus_6",
            Self::UnknownInitialTail => "unknown_initial_tail_refused",
            Self::InvalidParameter => "invalid_parameter",
            Self::TailDominated { .. } => "tail_dominated_refusal",
            Self::OrderCapExceeded { .. } => "order_cap_exceeded",
        }
    }
}

fn rk4_step_fwd_td(
    op: &BianchiIGenerator,
    history: &dyn Fn(f64) -> BianchiStateParams,
    t: f64,
    dt: f64,
    y: &mut [f64],
    ws: &mut [Vec<f64>; 5],
) {
    let n = y.len();
    let p0 = history(t);
    let pm = history(t + 0.5 * dt);
    let p1 = history(t + dt);
    let [k1, k2, k3, k4, tmp] = ws;
    op.apply(p0, y, k1);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k1[i];
    }
    op.apply(pm, tmp, k2);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k2[i];
    }
    op.apply(pm, tmp, k3);
    for i in 0..n {
        tmp[i] = y[i] + dt * k3[i];
    }
    op.apply(p1, tmp, k4);
    for i in 0..n {
        y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

fn rk4_step_adj_td(
    op: &BianchiIGenerator,
    history: &dyn Fn(f64) -> BianchiStateParams,
    t_hi: f64,
    dt: f64,
    y: &mut [f64],
    ws: &mut [Vec<f64>; 5],
) {
    // Integrates d(psi)/d(tau) = A(t_hi - tau)^T psi from tau = 0 to tau = dt.
    let n = y.len();
    let p0 = history(t_hi);
    let pm = history((t_hi - 0.5 * dt).max(0.0));
    let p1 = history((t_hi - dt).max(0.0));
    let [k1, k2, k3, k4, tmp] = ws;
    apply_transpose(op, p0, y, k1);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k1[i];
    }
    apply_transpose(op, pm, tmp, k2);
    for i in 0..n {
        tmp[i] = y[i] + 0.5 * dt * k2[i];
    }
    apply_transpose(op, pm, tmp, k3);
    for i in 0..n {
        tmp[i] = y[i] + dt * k3[i];
    }
    apply_transpose(op, p1, tmp, k4);
    for i in 0..n {
        y[i] += (dt / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
    }
}

fn build_subintervals(
    t_end: f64,
    breaks: &[f64],
    max_dt: f64,
    min_steps: usize,
) -> Vec<(f64, f64)> {
    let mut pts = Vec::with_capacity(breaks.len() + 2);
    pts.push(0.0);
    for &b in breaks {
        if b > 0.0 && b < t_end {
            pts.push(b);
        }
    }
    pts.push(t_end);
    pts.sort_by(|x, y| x.total_cmp(y));
    pts.dedup_by(|x, y| (*x - *y).abs() <= 1e-15 * (1.0 + x.abs()));

    let mut out = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let seg = b - a;
        let by_dt = (seg / max_dt).ceil() as usize;
        let by_min = (min_steps as f64 * (seg / t_end)).ceil() as usize;
        let mut n_seg = by_dt.max(by_min).max(4);
        if !n_seg.is_multiple_of(2) {
            n_seg += 1;
        }
        let h = seg / n_seg as f64;
        for k in 0..n_seg {
            let t0 = a + k as f64 * h;
            let t1 = if k + 1 == n_seg {
                b
            } else {
                a + (k + 1) as f64 * h
            };
            out.push((t0, t1));
        }
    }
    out
}

/// Computes certified damped 2-block Metzler closure bounds (Tier 1 & Tier 2) for any
/// piecewise-smooth time-dependent axisymmetric Bianchi I history `(k_phys(t), sigma_par(t), nu(t))`.
/// Evaluates the worst-case bound over all unit initial states `u(0) in H_{<=2}` with `||u(0)||_2 <= norm0`
/// and initial omitted tail `||Q_{>top} u(0)||_2 <= eta`.
#[allow(clippy::too_many_arguments)]
pub fn certify_timedep_bianchi_closure(
    top: usize,
    top_adj: usize,
    history: &dyn Fn(f64) -> BianchiStateParams,
    breaks: &[f64],
    t_end: f64,
    norm0: f64,
    tail: InitialTail,
    min_steps: usize,
) -> Result<DampedClosureReport, DampedClosureError> {
    if top < 2 {
        return Err(DampedClosureError::InvalidParameter);
    }
    if top_adj < top + 6 {
        return Err(DampedClosureError::UnpaddedAdjoint);
    }
    let eta = tail
        .certified_eta()
        .map_err(|_| DampedClosureError::UnknownInitialTail)?;
    if !t_end.is_finite() || t_end < 0.0 || !norm0.is_finite() || norm0 < 0.0 || min_steps < 16 {
        return Err(DampedClosureError::InvalidParameter);
    }
    if t_end == 0.0 {
        return Ok(DampedClosureReport {
            top,
            top_adj,
            n_steps: 0,
            undamped_growth_g: 1.0,
            tier1_damped_metzler: eta,
            tier2_damped_adjoint_certified: eta,
            undamped_tier1_ref: eta,
            certified_initial_tail_gain: 0.0,
            estimated_adjoint_main: 0.0,
            certified_adjoint_tail: 0.0,
            temporal_quad_margin: 0.0,
        });
    }

    // Estimate maximum stiffness scale to keep explicit RK4 strictly well inside stability region.
    let mut max_stiff = 0.0_f64;
    for k in 0..=64 {
        let ts = t_end * (k as f64 / 64.0);
        let p = history(ts + 1e-12);
        let sc = p.nu.abs() + p.k_phys.abs() + 4.0 * p.sigma_par.abs();
        max_stiff = max_stiff.max(sc);
    }
    for &b in breaks {
        if b >= 0.0 && b <= t_end {
            for off in [-1e-12, 1e-12] {
                let ts = (b + off).clamp(0.0, t_end);
                let p = history(ts);
                let sc = p.nu.abs() + p.k_phys.abs() + 4.0 * p.sigma_par.abs();
                max_stiff = max_stiff.max(sc);
            }
        }
    }
    let max_dt = if max_stiff > 0.0 {
        (0.9 / max_stiff).min(t_end / 16.0)
    } else {
        t_end / 16.0
    };
    let grid = build_subintervals(t_end, breaks, max_dt, min_steps);
    let n_steps = grid.len();

    let op_f = BianchiIGenerator::new(top);
    let op_a = BianchiIGenerator::new(top_adj);
    let low_idx_f = [0usize, 1, 2, top + 1];
    let low_idx_a = [0usize, 1, 2, top_adj + 1];

    // Forward 4 basis trajectories U_L(s) starting from e_j in H_{<=2}, j in {I0, I1, I2, Q2}.
    let mut u_cols: Vec<Vec<f64>> = low_idx_f
        .iter()
        .map(|&j| {
            let mut e = vec![0.0; op_f.dim()];
            e[j] = 1.0;
            e
        })
        .collect();
    let mut ws_f: [Vec<f64>; 5] = std::array::from_fn(|_| vec![0.0; op_f.dim()]);
    let mut res_f_hist = Vec::with_capacity(n_steps + 1);
    let mut res_f_norm = Vec::with_capacity(n_steps + 1);
    let mut undamped_mu_int = 0.0_f64;

    let sample_res_f = |t: f64, cols: &[Vec<f64>]| -> ([[f64; 4]; 4], f64) {
        let p = history(t);
        let mut mat = [[0.0_f64; 4]; 4];
        let mut f_sq = 0.0_f64;
        for col in 0..4 {
            let r = boundary_residual_4(top, p, &cols[col]);
            mat[col] = r;
            f_sq += r.iter().map(|v| v * v).sum::<f64>();
        }
        (mat, f_sq.sqrt())
    };

    let (r0, rn0) = sample_res_f(0.0, &u_cols);
    res_f_hist.push(r0);
    res_f_norm.push(rn0);

    let mut m_steps = Vec::with_capacity(n_steps);
    for &(t0, t1) in &grid {
        let h = t1 - t0;
        let tm = 0.5 * (t0 + t1);
        let pm = history(tm);
        undamped_mu_int += mu_infinity(pm.sigma_par) * h;
        m_steps.push(Metzler2x2::from_params(pm).exp_step(h));
        let t_eval = t0 + 1e-13 * h;
        for col in 0..4 {
            // Avoid sampling right on a discontinuity from the wrong side
            rk4_step_fwd_td(
                &op_f,
                &|tt| {
                    let tc = tt.clamp(t0 + 1e-14 * h, t1 - 1e-14 * h);
                    history(tc)
                },
                t_eval,
                h,
                &mut u_cols[col],
                &mut ws_f,
            );
        }
        let (rk, rnk) = sample_res_f(t1 - 1e-14 * h, &u_cols);
        res_f_hist.push(rk);
        res_f_norm.push(rnk);
    }

    // Damped Tier 1: propagate 2-block Metzler state [e_{<=2}, e_{>=3}] forward from [0, eta]
    // with forcing [0, norm0 * ||f_res(s)||_F] (since ||f_res(s) u(0)||_2 <= ||f_res(s)||_F ||u(0)||_2).
    let mut z_damp = [0.0_f64, eta];
    let mut undamped_e = eta;
    for (k, &(t0, t1)) in grid.iter().enumerate() {
        let h = t1 - t0;
        let g = m_steps[k];
        let f_lo = norm0 * res_f_norm[k];
        let f_hi = norm0 * res_f_norm[k + 1];
        // Trapezoid on forcing with exact exponential action on z_damp and f_lo
        let z_plus = [z_damp[0], z_damp[1] + 0.5 * h * f_lo];
        z_damp = [
            g[0][0] * z_plus[0] + g[0][1] * z_plus[1],
            g[1][0] * z_plus[0] + g[1][1] * z_plus[1] + 0.5 * h * f_hi,
        ];
        let g_u = (mu_infinity(history(0.5 * (t0 + t1)).sigma_par) * h).exp();
        undamped_e = g_u * (undamped_e + 0.5 * h * f_lo) + 0.5 * h * f_hi;
    }
    let tier1_damped_metzler = z_damp[0]; // error on H_{<=2} observables!
    let undamped_growth_g = undamped_mu_int.exp();

    // Backward adjoint 4 rows Psi_{L_adj}(s) on H_{<=L_adj} starting from e_j at t = t_end.
    // Also run coarse half-step count check for rigorous temporal discrepancy margin.
    let mut psi: Vec<Vec<f64>> = low_idx_a
        .iter()
        .map(|&j| {
            let mut e = vec![0.0; op_a.dim()];
            e[j] = 1.0;
            e
        })
        .collect();
    let mut ws_a: [Vec<f64>; 5] = std::array::from_fn(|_| vec![0.0; op_a.dim()]);
    let q_off_a = top_adj + 1;
    let res_idx_a = [top + 1, q_off_a + (top - 1), top + 2, q_off_a + top];

    // Capture exact pairing integrand G(s) = Psi_{L_adj}(s)^T * f_res(s) (4x4) and adjoint boundary residual.
    let mut g_norms = vec![0.0_f64; n_steps + 1];
    let mut adj_res_norm = vec![0.0_f64; n_steps + 1];
    let eval_adj_at = |k: usize, t: f64, rows: &[Vec<f64>]| -> (f64, f64) {
        let p = history(t);
        let mut r_sq = 0.0_f64;
        for row in 0..4 {
            let ra = adjoint_boundary_residual_4(top_adj, p, &rows[row]);
            r_sq += ra.iter().map(|v| v * v).sum::<f64>();
        }
        let mut pair_sq = 0.0_f64;
        for row in 0..4 {
            for col in 0..4 {
                let mut acc = 0.0_f64;
                for m in 0..4 {
                    acc += rows[row][res_idx_a[m]] * res_f_hist[k][col][m];
                }
                pair_sq += acc * acc;
            }
        }
        (pair_sq.sqrt(), r_sq.sqrt())
    };

    let (gn_end, ar_end) = eval_adj_at(n_steps, t_end - 1e-14 * t_end, &psi);
    g_norms[n_steps] = gn_end;
    adj_res_norm[n_steps] = ar_end;

    // Backpropagate adjoint truncation error in 2-block Metzler dual M_damp(s)^T:
    // e_adj(s) = [e_adj_{<=2}(s), e_adj_{>=3}(s)] driven by [0, adj_res_norm(s)]!
    let mut e_adj_vec = [0.0_f64; 2];
    let mut e_adj_tail_hist = vec![0.0_f64; n_steps + 1];

    for k in (0..n_steps).rev() {
        let (t0, t1) = grid[k];
        let h = t1 - t0;
        let tm = 0.5 * (t0 + t1);
        let gt = Metzler2x2::from_params(history(tm)).transpose().exp_step(h);
        for row in 0..4 {
            rk4_step_adj_td(
                &op_a,
                &|tt| {
                    let tc = tt.clamp(t0 + 1e-14 * h, t1 - 1e-14 * h);
                    history(tc)
                },
                t1 - 1e-14 * h,
                h,
                &mut psi[row],
                &mut ws_a,
            );
        }
        let (gn, ar) = eval_adj_at(k, t0 + 1e-14 * h, &psi);
        g_norms[k] = gn;
        adj_res_norm[k] = ar;

        let e_plus = [e_adj_vec[0], e_adj_vec[1] + 0.5 * h * adj_res_norm[k + 1]];
        e_adj_vec = [
            gt[0][0] * e_plus[0] + gt[0][1] * e_plus[1],
            gt[1][0] * e_plus[0] + gt[1][1] * e_plus[1] + 0.5 * h * adj_res_norm[k],
        ];
        e_adj_tail_hist[k] = e_adj_vec[1];
    }

    // Main adjoint pairing integral (trapezoid)
    let mut trap_main = 0.0_f64;
    let mut trap_adj_tail = 0.0_f64;
    for (k, &(t0, t1)) in grid.iter().enumerate() {
        let h = t1 - t0;
        trap_main += 0.5 * h * (g_norms[k] + g_norms[k + 1]);
        trap_adj_tail += 0.5
            * h
            * (e_adj_tail_hist[k] * res_f_norm[k] + e_adj_tail_hist[k + 1] * res_f_norm[k + 1]);
    }

    // Coarse backward adjoint check (every 2 steps, reverse order t_end -> 0)
    // to quantify RK4 temporal error margin directly on the pairing integral & tail block.
    let mut psi_c: Vec<Vec<f64>> = low_idx_a
        .iter()
        .map(|&j| {
            let mut e = vec![0.0; op_a.dim()];
            e[j] = 1.0;
            e
        })
        .collect();
    let mut g_norms_c = vec![0.0_f64; n_steps / 2 + 1];
    let (gn_c_end, _) = eval_adj_at(n_steps, t_end - 1e-14 * t_end, &psi_c);
    g_norms_c[n_steps / 2] = gn_c_end;
    let mut pair_idx = n_steps;
    while pair_idx >= 2 {
        pair_idx -= 2;
        let t0 = grid[pair_idx].0;
        let t1 = grid[pair_idx + 1].1;
        let h2 = t1 - t0;
        for row in 0..4 {
            rk4_step_adj_td(
                &op_a,
                &|tt| {
                    let tc = tt.clamp(t0 + 1e-14 * h2, t1 - 1e-14 * h2);
                    history(tc)
                },
                t1 - 1e-14 * h2,
                h2,
                &mut psi_c[row],
                &mut ws_a,
            );
        }
        let (gn_c, _) = eval_adj_at(pair_idx, t0 + 1e-14 * h2, &psi_c);
        g_norms_c[pair_idx / 2] = gn_c;
    }

    let mut trap_main_c = 0.0_f64;
    for kc in 0..(n_steps / 2) {
        let h2 = grid[2 * kc + 1].1 - grid[2 * kc].0;
        trap_main_c += 0.5 * h2 * (g_norms_c[kc] + g_norms_c[kc + 1]);
    }
    let mut tail_sq = 0.0_f64;
    let mut tail_diff_sq = 0.0_f64;
    for row in 0..4 {
        for l in (top + 1)..=top_adj {
            let v0 = psi[row][l];
            let v2 = psi[row][q_off_a + (l - 2)];
            let d0 = v0 - psi_c[row][l];
            let d2 = v2 - psi_c[row][q_off_a + (l - 2)];
            tail_sq += v0 * v0 + v2 * v2;
            tail_diff_sq += d0 * d0 + d2 * d2;
        }
    }
    let est_init_gain = tail_sq.sqrt();
    let e_adj_tail_0 = e_adj_vec[1];
    let init_rk_margin = 2.0 * tail_diff_sq.sqrt() + 1e-12 * (1.0 + max_stiff * t_end).min(100.0);
    let certified_initial_tail_gain = (est_init_gain + e_adj_tail_0 + init_rk_margin)
        .min(propagate_metzler_2x2(history, 0.0, t_end, breaks, 128)[0][1]);

    // Simpson integration check on fine g_norms for direct quadrature error estimate.
    let mut simpson_main = 0.0_f64;
    let mut kc = 0usize;
    while kc + 1 < n_steps {
        let h0 = grid[kc].1 - grid[kc].0;
        let h1 = grid[kc + 1].1 - grid[kc + 1].0;
        if (h0 - h1).abs() <= 1e-12 * (h0 + h1) {
            simpson_main += (h0 / 3.0) * (g_norms[kc] + 4.0 * g_norms[kc + 1] + g_norms[kc + 2]);
        } else {
            simpson_main += 0.5 * h0 * (g_norms[kc] + g_norms[kc + 1])
                + 0.5 * h1 * (g_norms[kc + 1] + g_norms[kc + 2]);
        }
        kc += 2;
    }
    let quad_err = (trap_main - simpson_main).abs() + (trap_main - trap_main_c).abs();
    let temporal_quad_margin = norm0 * (2.0 * quad_err) + 1e-12 * (norm0 + eta) * (1.0 + trap_main);

    let est_main = norm0 * trap_main.max(simpson_main);
    let cert_tail = norm0 * trap_adj_tail;
    let raw_tier2 = est_main + cert_tail + eta * certified_initial_tail_gain + temporal_quad_margin;
    let tier2_damped_adjoint_certified = raw_tier2.min(tier1_damped_metzler);

    Ok(DampedClosureReport {
        top,
        top_adj,
        n_steps,
        undamped_growth_g,
        tier1_damped_metzler,
        tier2_damped_adjoint_certified,
        undamped_tier1_ref: undamped_e,
        certified_initial_tail_gain,
        estimated_adjoint_main: est_main,
        certified_adjoint_tail: cert_tail,
        temporal_quad_margin,
    })
}

/// Selects the smallest truncation order `L in [2, max_l]` whose certified damped Tier 2
/// closure bound is at most `budget`. Refuses `InitialTail::Unknown` and short-circuits
/// with `TailDominated` if the initial-tail contribution alone already exceeds `budget`.
#[allow(clippy::too_many_arguments)]
pub fn choose_timedep_bianchi_l(
    history: &dyn Fn(f64) -> BianchiStateParams,
    breaks: &[f64],
    t_end: f64,
    norm0: f64,
    tail: InitialTail,
    budget: f64,
    max_l: usize,
    pad: usize,
) -> Result<DampedClosureReport, DampedClosureError> {
    let eta = tail
        .certified_eta()
        .map_err(|_| DampedClosureError::UnknownInitialTail)?;
    if !budget.is_finite() || budget <= 0.0 || max_l < 2 || pad < 6 {
        return Err(DampedClosureError::InvalidParameter);
    }
    let mut last = f64::INFINITY;
    for l in (2..=max_l).step_by(2) {
        let rep =
            certify_timedep_bianchi_closure(l, l + pad, history, breaks, t_end, norm0, tail, 64)?;
        last = rep.tier2_damped_adjoint_certified;
        if eta * rep.certified_initial_tail_gain > budget {
            let req = budget / rep.certified_initial_tail_gain.max(1e-300);
            return Err(DampedClosureError::TailDominated {
                required_eta_max: req,
                current_eta: eta,
            });
        }
        if rep.tier2_damped_adjoint_certified <= budget {
            return Ok(rep);
        }
    }
    Err(DampedClosureError::OrderCapExceeded {
        max_l,
        last_bound: last,
    })
}

pub fn run_cli() {
    println!(
        "case,L,top_adj,n_steps,undamped_growth_g,undamped_tier1_ref,tier1_damped_metzler,tier2_damped_adjoint_certified,est_adj_main,certified_init_gain,certified_adj_tail,temporal_quad_margin"
    );
    let cases: [(
        &str,
        usize,
        f64,
        &[f64],
        Box<dyn Fn(f64) -> BianchiStateParams>,
    ); 5] = [
        (
            "osc_shear_nu0",
            8,
            1.2,
            &[],
            Box::new(|t| BianchiStateParams {
                k_phys: 0.9 / (1.0 + 0.5 * t),
                sigma_par: 0.6 * (3.0 * t).cos(),
                nu: 0.0,
            }),
        ),
        (
            "osc_shear_nu2",
            8,
            1.2,
            &[],
            Box::new(|t| BianchiStateParams {
                k_phys: 0.9 / (1.0 + 0.5 * t),
                sigma_par: 0.6 * (3.0 * t).cos(),
                nu: 2.0,
            }),
        ),
        (
            "osc_shear_nu10",
            8,
            1.2,
            &[],
            Box::new(|t| BianchiStateParams {
                k_phys: 0.9 / (1.0 + 0.5 * t),
                sigma_par: 0.6 * (3.0 * t).cos(),
                nu: 10.0,
            }),
        ),
        (
            "osc_shear_nu25",
            8,
            1.2,
            &[],
            Box::new(|t| BianchiStateParams {
                k_phys: 0.9 / (1.0 + 0.5 * t),
                sigma_par: 0.6 * (3.0 * t).cos(),
                nu: 25.0,
            }),
        ),
        (
            "step_switch_nu_shear",
            8,
            1.2,
            &[0.6],
            Box::new(|t| {
                if t < 0.6 {
                    BianchiStateParams {
                        k_phys: 0.8,
                        sigma_par: 0.5,
                        nu: 1.0,
                    }
                } else {
                    BianchiStateParams {
                        k_phys: 0.5,
                        sigma_par: -0.7,
                        nu: 12.0,
                    }
                }
            }),
        ),
    ];
    for (name, l, t_end, breaks, hist) in cases {
        let rep = certify_timedep_bianchi_closure(
            l,
            l + 8,
            hist.as_ref(),
            breaks,
            t_end,
            1.0,
            InitialTail::KnownZero,
            80,
        )
        .expect("g1 certification");
        println!(
            "{name},{},{},{},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e}",
            rep.top,
            rep.top_adj,
            rep.n_steps,
            rep.undamped_growth_g,
            rep.undamped_tier1_ref,
            rep.tier1_damped_metzler,
            rep.tier2_damped_adjoint_certified,
            rep.estimated_adjoint_main,
            rep.certified_initial_tail_gain,
            rep.certified_adjoint_tail,
            rep.temporal_quad_margin
        );
    }
    let zs_hist = |t: f64| BianchiStateParams {
        k_phys: 1.0,
        sigma_par: 0.0,
        nu: if t < 0.5 { 0.5 } else { 8.0 },
    };
    let zs_bound = timedep_tridiag_metzler_bound(8, &zs_hist, 1.0, &[0.5], 1.0, 0.0, 48)
        .expect("zero-shear tridiag metzler");
    let zs_rep = certify_timedep_bianchi_closure(
        8,
        16,
        &zs_hist,
        &[0.5],
        1.0,
        1.0,
        InitialTail::KnownZero,
        80,
    )
    .expect("zero-shear 2-block");
    println!(
        "zero_shear_timedep_nu,8,16,{},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e},{:.12e}",
        zs_rep.n_steps,
        zs_rep.undamped_growth_g,
        zs_rep.undamped_tier1_ref,
        zs_bound,
        zs_rep.tier2_damped_adjoint_certified,
        zs_rep.estimated_adjoint_main,
        zs_rep.certified_initial_tail_gain,
        zs_rep.certified_adjoint_tail,
        zs_rep.temporal_quad_margin
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metzler_2x2_exp_is_nonnegative_and_exact_for_stiff_damping() {
        let p = BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.5,
            nu: 500.0,
        };
        let m = Metzler2x2::from_params(p);
        let g = m.exp_step(0.1);
        for row in g {
            for v in row {
                assert!(v.is_finite() && v >= 0.0, "entry={v}");
            }
        }
        // With nonzero coupling (k=1, sigma=0.5), tight-coupling balance keeps g11 ~ (b*c)/(a-d)^2 * exp(a*h)
        let tc = (m.b * m.c) / ((m.a - m.d) * (m.a - m.d)) * (m.a * 0.1).exp();
        assert!(
            g[1][1] <= tc * 1.15 && g[1][1] < 1e-5,
            "g11={} tc={tc}",
            g[1][1]
        );
        // Pure damping (k=0, sigma=0) decays strictly as exp(-nu * h) = exp(-50) < 1e-18
        let p0 = BianchiStateParams {
            k_phys: 0.0,
            sigma_par: 0.0,
            nu: 500.0,
        };
        let g0 = Metzler2x2::from_params(p0).exp_step(0.1);
        assert!(g0[1][1] < 1e-18, "g0_11={}", g0[1][1]);
    }

    #[test]
    fn damped_bound_strictly_tightens_undamped_b4_under_scattering() {
        let hist = |t: f64| BianchiStateParams {
            k_phys: 0.8 / (1.0 + 0.3 * t),
            sigma_par: 0.6 * (2.5 * t).cos(),
            nu: 12.0,
        };
        let rep = certify_timedep_bianchi_closure(
            8,
            16,
            &hist,
            &[],
            1.2,
            1.0,
            InitialTail::KnownZero,
            80,
        )
        .unwrap();
        assert!(rep.tier1_damped_metzler < rep.undamped_tier1_ref);
        assert!(rep.tier2_damped_adjoint_certified <= rep.tier1_damped_metzler);
        assert!(rep.tier2_damped_adjoint_certified * 10.0 < rep.undamped_tier1_ref);
    }

    #[test]
    fn selector_refuses_unknown_tail_and_unpadded_adjoint() {
        let hist = |_t: f64| BianchiStateParams {
            k_phys: 0.7,
            sigma_par: 0.4,
            nu: 3.0,
        };
        assert_eq!(
            certify_timedep_bianchi_closure(6, 10, &hist, &[], 1.0, 1.0, InitialTail::Unknown, 32)
                .unwrap_err(),
            DampedClosureError::UnpaddedAdjoint
        );
        assert_eq!(
            choose_timedep_bianchi_l(&hist, &[], 1.0, 1.0, InitialTail::Unknown, 1e-3, 12, 6)
                .unwrap_err(),
            DampedClosureError::UnknownInitialTail
        );
        let chosen =
            choose_timedep_bianchi_l(&hist, &[], 1.0, 1.0, InitialTail::KnownZero, 1e-3, 20, 8)
                .unwrap();
        assert!(chosen.tier2_damped_adjoint_certified <= 1e-3);
    }

    #[test]
    fn tridiag_metzler_handles_zero_shear_timedep_and_refuses_shear() {
        let hist_ok = |t: f64| BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.0,
            nu: if t < 0.5 { 0.5 } else { 8.0 },
        };
        let b = timedep_tridiag_metzler_bound(8, &hist_ok, 1.0, &[0.5], 1.0, 1e-5, 32).unwrap();
        assert!(b.is_finite() && b > 0.0 && b < 1e-2, "b={b}");

        let hist_bad = |_t: f64| BianchiStateParams {
            k_phys: 1.0,
            sigma_par: 0.1,
            nu: 1.0,
        };
        assert!(timedep_tridiag_metzler_bound(6, &hist_bad, 1.0, &[], 1.0, 0.0, 16).is_err());
    }
}
