use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::{
    AdaptiveStepConfig, FastInteriorControl, OdeProblem, StageLinearSystem,
    integrate_rodas5p_fast_client_dense_observed_with_interior,
    stage_clients::{MassArithmeticDefect, MassDenseLuClient, MassSafetyMode, StageMass},
};
use serde::Serialize;
use vigilode::{
    Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, Status,
    Tier, VigilODE,
};

const E1_T_EVAL: [f64; 8] = [0.0, 0.4, 4.0, 40.0, 400.0, 4000.0, 20000.0, 100000.0];
const E2_T_EVAL: [f64; 12] = [
    0.0,
    16.363636363636363,
    32.72727272727273,
    49.09090909090909,
    65.45454545454545,
    81.81818181818181,
    98.18181818181819,
    114.54545454545455,
    130.9090909090909,
    147.27272727272728,
    163.63636363636363,
    180.0,
];
const E3_T_EVAL: [f64; 12] = [
    0.0,
    0.018181818181818184,
    0.03636363636363637,
    0.05454545454545456,
    0.07272727272727274,
    0.09090909090909091,
    0.10909090909090911,
    0.1272727272727273,
    0.14545454545454548,
    0.16363636363636364,
    0.18181818181818182,
    0.2,
];

#[derive(Clone, Copy)]
enum DaeCase {
    E1Robertson,
    E2AkzoNobel,
    E3Transistor { amp: f64 },
}

impl DaeCase {
    fn id(&self) -> &'static str {
        match self {
            Self::E1Robertson => "E1_robertson_dae",
            Self::E2AkzoNobel => "E2_akzo_nobel_dae",
            Self::E3Transistor { amp } if (*amp - 0.1).abs() < 1e-15 => {
                "E3_transistor_amplifier_dae"
            }
            Self::E3Transistor { .. } => "E3_transistor_amplifier_dae_amp0p4_diag",
        }
    }

    fn dim(&self) -> usize {
        match self {
            Self::E1Robertson => 3,
            Self::E2AkzoNobel => 6,
            Self::E3Transistor { .. } => 8,
        }
    }

    fn t_span(&self) -> (f64, f64) {
        match self {
            Self::E1Robertson => (0.0, 100000.0),
            Self::E2AkzoNobel => (0.0, 180.0),
            Self::E3Transistor { .. } => (0.0, 0.2),
        }
    }

    fn t_eval(&self) -> &'static [f64] {
        match self {
            Self::E1Robertson => &E1_T_EVAL,
            Self::E2AkzoNobel => &E2_T_EVAL,
            Self::E3Transistor { .. } => &E3_T_EVAL,
        }
    }

    fn y0(&self) -> Vec<f64> {
        match self {
            Self::E1Robertson => vec![1.0, 0.0, 0.0],
            Self::E2AkzoNobel => vec![0.444, 0.00123, 0.0, 0.007, 0.0, 0.35999964],
            Self::E3Transistor { .. } => vec![0.0, 3.0, 3.0, 6.0, 3.0, 3.0, 6.0, 0.0],
        }
    }

    fn h0(&self) -> f64 {
        // Match Options::default().h0 = 1e-3 used by arms_vigilode.rs!
        1.0e-3
    }

    fn atol_for(&self, rtol: f64) -> f64 {
        match self {
            Self::E1Robertson => (rtol * 1.0e-4).max(1.0e-15),
            Self::E2AkzoNobel => (rtol * 1.0e-2).max(1.0e-15),
            Self::E3Transistor { .. } => rtol * 1.0e-2,
        }
    }

    fn mass_matrix(&self) -> Vec<f64> {
        match self {
            Self::E1Robertson => vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            Self::E2AkzoNobel => {
                let mut m = vec![0.0; 36];
                for i in 0..5 {
                    m[i * 6 + i] = 1.0;
                }
                m
            }
            Self::E3Transistor { .. } => {
                let mut m = vec![0.0; 64];
                let c1 = 1.0e-6;
                let c2 = 2.0e-6;
                let c3 = 3.0e-6;
                let c4 = 4.0e-6;
                let c5 = 5.0e-6;
                m[0] = -c1;
                m[1] = c1;
                m[8] = c1;
                m[9] = -c1;
                m[2 * 8 + 2] = -c2;
                m[3 * 8 + 3] = -c3;
                m[3 * 8 + 4] = c3;
                m[4 * 8 + 3] = c3;
                m[4 * 8 + 4] = -c3;
                m[5 * 8 + 5] = -c4;
                m[6 * 8 + 6] = -c5;
                m[6 * 8 + 7] = c5;
                m[7 * 8 + 6] = c5;
                m[7 * 8 + 7] = -c5;
                m
            }
        }
    }

    fn rhs(&self, t: f64, y: &[f64], dy: &mut [f64]) {
        match *self {
            Self::E1Robertson => {
                dy[0] = -0.04 * y[0] + 1.0e4 * y[1] * y[2];
                dy[1] = 0.04 * y[0] - 1.0e4 * y[1] * y[2] - 3.0e7 * y[1] * y[1];
                dy[2] = y[0] + y[1] + y[2] - 1.0;
            }
            Self::E2AkzoNobel => {
                let k1 = 18.7;
                let k2 = 0.58;
                let k3 = 0.09;
                let k4 = 0.42;
                let kk = 34.4;
                let kla = 3.3;
                let ks = 115.83;
                let pco2 = 0.9;
                let hh = 737.0;
                let s2 = y[1].max(0.0).sqrt();
                let r1 = k1 * y[0].powi(4) * s2;
                let r2 = k2 * y[2] * y[3];
                let r3 = (k2 / kk) * y[0] * y[4];
                let r4 = k3 * y[0] * y[3] * y[3];
                let r5 = k4 * y[5] * y[5] * s2;
                let fin = kla * (pco2 / hh - y[1]);
                dy[0] = -2.0 * r1 + r2 - r3 - r4;
                dy[1] = -0.5 * r1 - r4 - 0.5 * r5 + fin;
                dy[2] = r1 - r2 + r3;
                dy[3] = -r2 + r3 - 2.0 * r4;
                dy[4] = r2 - r3 + r5;
                dy[5] = ks * y[0] * y[3] - y[5];
            }
            Self::E3Transistor { amp } => {
                let ub = 6.0;
                let uf = 0.026;
                let alpha = 0.99;
                let beta = 1.0e-6;
                let r0 = 1000.0;
                let rk = 9000.0;
                let ue = amp * (200.0 * PI * t).sin();
                let g1 = beta * ((y[1] - y[2]) / uf).exp_m1();
                let g2 = beta * ((y[4] - y[5]) / uf).exp_m1();
                dy[0] = (y[0] - ue) / r0;
                dy[1] = y[1] / rk + (y[1] - ub) / rk + (1.0 - alpha) * g1;
                dy[2] = y[2] / rk - g1;
                dy[3] = (y[3] - ub) / rk + alpha * g1;
                dy[4] = y[4] / rk + (y[4] - ub) / rk + (1.0 - alpha) * g2;
                dy[5] = y[5] / rk - g2;
                dy[6] = (y[6] - ub) / rk + alpha * g2;
                dy[7] = y[7] / rk;
            }
        }
    }

    fn jac_dense(&self, _t: f64, y: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        let n = self.dim();
        let mut emit = |i: usize, j: usize, v: f64| {
            out[i * n + j] += v;
        };
        match *self {
            Self::E1Robertson => {
                emit(0, 0, -0.04);
                emit(0, 1, 1.0e4 * y[2]);
                emit(0, 2, 1.0e4 * y[1]);
                emit(1, 0, 0.04);
                emit(1, 1, -1.0e4 * y[2] - 6.0e7 * y[1]);
                emit(1, 2, -1.0e4 * y[1]);
                emit(2, 0, 1.0);
                emit(2, 1, 1.0);
                emit(2, 2, 1.0);
            }
            Self::E2AkzoNobel => {
                let k1 = 18.7;
                let k2 = 0.58;
                let k3 = 0.09;
                let k4 = 0.42;
                let kk = 34.4;
                let kla = 3.3;
                let ks = 115.83;
                let y2_pos = y[1].max(1.0e-30);
                let s2 = y2_pos.sqrt();
                let dr1_0 = 4.0 * k1 * y[0].powi(3) * s2;
                let dr1_1 = 0.5 * k1 * y[0].powi(4) / s2;
                let dr2_2 = k2 * y[3];
                let dr2_3 = k2 * y[2];
                let dr3_0 = (k2 / kk) * y[4];
                let dr3_4 = (k2 / kk) * y[0];
                let dr4_0 = k3 * y[3] * y[3];
                let dr4_3 = 2.0 * k3 * y[0] * y[3];
                let dr5_1 = 0.5 * k4 * y[5] * y[5] / s2;
                let dr5_5 = 2.0 * k4 * y[5] * s2;

                emit(0, 0, -2.0 * dr1_0 - dr3_0 - dr4_0);
                emit(0, 1, -2.0 * dr1_1);
                emit(0, 2, dr2_2);
                emit(0, 3, dr2_3 - dr4_3);
                emit(0, 4, -dr3_4);

                emit(1, 0, -0.5 * dr1_0 - dr4_0);
                emit(1, 1, -0.5 * dr1_1 - 0.5 * dr5_1 - kla);
                emit(1, 3, -dr4_3);
                emit(1, 5, -0.5 * dr5_5);

                emit(2, 0, dr1_0 + dr3_0);
                emit(2, 1, dr1_1);
                emit(2, 2, -dr2_2);
                emit(2, 3, -dr2_3);
                emit(2, 4, dr3_4);

                emit(3, 0, dr3_0 - 2.0 * dr4_0);
                emit(3, 2, -dr2_2);
                emit(3, 3, -dr2_3 - 2.0 * dr4_3);
                emit(3, 4, dr3_4);

                emit(4, 0, -dr3_0);
                emit(4, 1, dr5_1);
                emit(4, 2, dr2_2);
                emit(4, 3, dr2_3);
                emit(4, 4, -dr3_4);
                emit(4, 5, dr5_5);

                emit(5, 0, ks * y[3]);
                emit(5, 3, ks * y[0]);
                emit(5, 5, -1.0);
            }
            Self::E3Transistor { .. } => {
                let uf = 0.026;
                let alpha = 0.99;
                let beta = 1.0e-6;
                let r0 = 1000.0;
                let rk = 9000.0;
                let dg1 = (beta / uf) * ((y[1] - y[2]) / uf).exp();
                let dg2 = (beta / uf) * ((y[4] - y[5]) / uf).exp();
                emit(0, 0, 1.0 / r0);
                emit(1, 1, 2.0 / rk + (1.0 - alpha) * dg1);
                emit(1, 2, -(1.0 - alpha) * dg1);
                emit(2, 1, -dg1);
                emit(2, 2, 1.0 / rk + dg1);
                emit(3, 1, alpha * dg1);
                emit(3, 2, -alpha * dg1);
                emit(3, 3, 1.0 / rk);
                emit(4, 4, 2.0 / rk + (1.0 - alpha) * dg2);
                emit(4, 5, -(1.0 - alpha) * dg2);
                emit(5, 4, -dg2);
                emit(5, 5, 1.0 / rk + dg2);
                emit(6, 4, alpha * dg2);
                emit(6, 5, -alpha * dg2);
                emit(6, 6, 1.0 / rk);
                emit(7, 7, 1.0 / rk);
            }
        }
    }

    fn df_dt(&self, t: f64, _y: &[f64], out: &mut [f64]) {
        out.fill(0.0);
        if let Self::E3Transistor { amp } = *self {
            let ue_dot = amp * 200.0 * PI * (200.0 * PI * t).cos();
            out[0] = -ue_dot / 1000.0;
        }
    }

    fn is_autonomous(&self) -> bool {
        !matches!(self, Self::E3Transistor { .. })
    }

    fn algebraic_hints(&self) -> Option<Vec<Option<f64>>> {
        match self {
            Self::E1Robertson => Some(vec![None, None, Some(1.0)]),
            Self::E2AkzoNobel => Some(vec![None, None, None, None, None, Some(1.0)]),
            Self::E3Transistor { .. } => None,
        }
    }

    /// Exact algebraic constraint residuals |g(t, y)| for the singular mass matrix left-kernel.
    fn algebraic_residual(&self, t: f64, y: &[f64]) -> (f64, f64, Vec<f64>) {
        let mut f = vec![0.0; self.dim()];
        self.rhs(t, y, &mut f);
        match *self {
            Self::E1Robertson => {
                let g = (y[0] + y[1] + y[2] - 1.0).abs();
                (g, g, vec![g])
            }
            Self::E2AkzoNobel => {
                let g = (115.83 * y[0] * y[3] - y[5]).abs();
                (g, g, vec![g])
            }
            Self::E3Transistor { .. } => {
                let g1 = (f[0] + f[1]).abs();
                let g2 = (f[3] + f[4]).abs();
                let g3 = (f[6] + f[7]).abs();
                let raw = g1.max(g2).max(g3);
                let scaled = (g1 * 1000.0).max(g2 * 9000.0).max(g3 * 9000.0);
                (raw, scaled, vec![g1, g2, g3])
            }
        }
    }

    fn build_problem(&self) -> Problem {
        let case = *self;
        let mut p = Problem::new(case.dim(), move |t, y, dy| {
            case.rhs(t, y, dy);
            Ok::<(), CallbackError>(())
        })
        .jacobian(Jacobian::dense(move |t, y, jac| {
            case.jac_dense(t, y, jac);
            Ok(())
        }))
        .mass(case.mass_matrix());
        if case.is_autonomous() {
            p = p.autonomous();
        } else {
            p = p.time_derivative(move |t, y, out| {
                case.df_dt(t, y, out);
                Ok(())
            });
        }
        p
    }

    fn build_driver_ode_no_mass(&self) -> CoreResult<OdeProblem> {
        let case = *self;
        let n = case.dim();
        let rhs = Arc::new(move |t: f64, y: &[f64], dy: &mut [f64]| -> CoreResult<()> {
            case.rhs(t, y, dy);
            Ok(())
        });
        let jac = Arc::new(move |t: f64, y: &[f64]| -> CoreResult<DenseMatrix> {
            let mut flat = vec![0.0; n * n];
            case.jac_dense(t, y, &mut flat);
            let rows: Vec<Vec<f64>> = flat.chunks_exact(n).map(|r| r.to_vec()).collect();
            DenseMatrix::from_vec_rows(rows)
        });
        let pt: Option<Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>> =
            if case.is_autonomous() {
                None
            } else {
                Some(Arc::new(
                    move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
                        case.df_dt(t, y, out);
                        Ok(())
                    },
                ))
            };
        OdeProblem::new(
            case.id(),
            n,
            rhs,
            None,
            Some(jac),
            None,
            pt,
            case.is_autonomous(),
            None,
            None,
        )
    }
}

/// Exact derivative P'(t) of a degree-<=4 polynomial segment [t_old, t_new] via 5-node Lagrange.
fn quartic_derivative_at(
    eval_fn: &dyn Fn(f64) -> Option<Vec<f64>>,
    t_old: f64,
    t_new: f64,
    t: f64,
    n: usize,
) -> Option<Vec<f64>> {
    let h = t_new - t_old;
    if !(h > 0.0 && h.is_finite()) {
        return None;
    }
    let nodes = [0.0_f64, 0.25, 0.5, 0.75, 1.0];
    let vals: [Vec<f64>; 5] = [
        eval_fn(t_old)?,
        eval_fn(t_old + 0.25 * h)?,
        eval_fn(t_old + 0.5 * h)?,
        eval_fn(t_old + 0.75 * h)?,
        eval_fn(t_new)?,
    ];
    let theta = ((t - t_old) / h).clamp(0.0, 1.0);
    let mut lprime = [0.0_f64; 5];
    for j in 0..5 {
        let mut denom = 1.0;
        for m in 0..5 {
            if m != j {
                denom *= nodes[j] - nodes[m];
            }
        }
        let mut numer = 0.0;
        for k in 0..5 {
            if k == j {
                continue;
            }
            let mut prod = 1.0;
            for m in 0..5 {
                if m != j && m != k {
                    prod *= theta - nodes[m];
                }
            }
            numer += prod;
        }
        lprime[j] = numer / denom;
    }
    let mut d = vec![0.0; n];
    for c in 0..n {
        let mut s = 0.0;
        for j in 0..5 {
            s += lprime[j] * vals[j][c];
        }
        d[c] = s / h;
    }
    Some(d)
}

#[derive(Serialize)]
struct DenseDefectReport {
    t_eval_max_alg_raw: f64,
    t_eval_max_alg_scaled: f64,
    t_eval_per_point_alg_raw: Vec<f64>,
    t_eval_per_point_alg_scaled: Vec<f64>,
    t_eval_max_dae_defect_inf: f64,
    t_eval_per_point_dae_defect_inf: Vec<f64>,
    t_eval_step_sizes: Vec<f64>,
    t_eval_thetas: Vec<f64>,
    dense_grid_100_max_alg_raw: f64,
    dense_grid_100_max_alg_scaled: f64,
    dense_grid_100_max_dae_defect_inf: f64,
    dense_grid_100_worst_t: f64,
    min_step_h: f64,
    median_step_h: f64,
    max_step_h: f64,
}

fn compute_defect_report(
    case: DaeCase,
    step_times: &[f64],
    eval_fn: &dyn Fn(f64) -> Option<Vec<f64>>,
) -> DenseDefectReport {
    let n = case.dim();
    let mass = case.mass_matrix();
    let t_eval = case.t_eval();
    let mut hs: Vec<f64> = step_times.windows(2).map(|w| w[1] - w[0]).collect();
    hs.sort_by(|a, b| a.total_cmp(b));
    let min_step_h = hs.first().copied().unwrap_or(0.0);
    let max_step_h = hs.last().copied().unwrap_or(0.0);
    let median_step_h = if hs.is_empty() { 0.0 } else { hs[hs.len() / 2] };

    let defect_at = |t: f64| -> (f64, f64, f64, f64, f64) {
        let y = match eval_fn(t) {
            Some(v) => v,
            None => return (f64::NAN, f64::NAN, f64::NAN, 0.0, 0.0),
        };
        let (alg_raw, alg_scaled, _) = case.algebraic_residual(t, &y);
        if step_times.len() < 2 {
            return (alg_raw, alg_scaled, f64::NAN, 0.0, 0.0);
        }
        let idx = if t <= step_times[0] {
            0
        } else {
            let pos = step_times[1..].partition_point(|&end| end < t);
            pos.min(step_times.len() - 2)
        };
        let t_old = step_times[idx];
        let t_new = step_times[idx + 1];
        let h = t_new - t_old;
        let theta = ((t - t_old) / h).clamp(0.0, 1.0);
        let yp = match quartic_derivative_at(eval_fn, t_old, t_new, t, n) {
            Some(v) => v,
            None => return (alg_raw, alg_scaled, f64::NAN, h, theta),
        };
        let mut f = vec![0.0; n];
        case.rhs(t, &y, &mut f);
        let mut max_def = 0.0_f64;
        for i in 0..n {
            let mut myp = 0.0;
            for j in 0..n {
                myp += mass[i * n + j] * yp[j];
            }
            let d = (myp - f[i]).abs();
            if d > max_def {
                max_def = d;
            }
        }
        (alg_raw, alg_scaled, max_def, h, theta)
    };

    let mut t_eval_max_alg_raw = 0.0_f64;
    let mut t_eval_max_alg_scaled = 0.0_f64;
    let mut t_eval_max_dae_defect_inf = 0.0_f64;
    let mut t_eval_per_point_alg_raw = Vec::with_capacity(t_eval.len());
    let mut t_eval_per_point_alg_scaled = Vec::with_capacity(t_eval.len());
    let mut t_eval_per_point_dae_defect_inf = Vec::with_capacity(t_eval.len());
    let mut t_eval_step_sizes = Vec::with_capacity(t_eval.len());
    let mut t_eval_thetas = Vec::with_capacity(t_eval.len());

    for &tk in t_eval {
        let (ar, ascl, def, h, th) = defect_at(tk);
        t_eval_max_alg_raw = t_eval_max_alg_raw.max(ar);
        t_eval_max_alg_scaled = t_eval_max_alg_scaled.max(ascl);
        t_eval_max_dae_defect_inf = t_eval_max_dae_defect_inf.max(def);
        t_eval_per_point_alg_raw.push(ar);
        t_eval_per_point_alg_scaled.push(ascl);
        t_eval_per_point_dae_defect_inf.push(def);
        t_eval_step_sizes.push(h);
        t_eval_thetas.push(th);
    }

    let (t0, t1) = case.t_span();
    let mut g_alg_raw = 0.0_f64;
    let mut g_alg_scaled = 0.0_f64;
    let mut g_def = 0.0_f64;
    let mut worst_t = t0;
    for k in 1..100 {
        let tk = t0 + (t1 - t0) * (k as f64) / 100.0;
        let (ar, ascl, def, _, _) = defect_at(tk);
        g_alg_raw = g_alg_raw.max(ar);
        g_alg_scaled = g_alg_scaled.max(ascl);
        if def > g_def {
            g_def = def;
            worst_t = tk;
        }
    }

    DenseDefectReport {
        t_eval_max_alg_raw,
        t_eval_max_alg_scaled,
        t_eval_per_point_alg_raw,
        t_eval_per_point_alg_scaled,
        t_eval_max_dae_defect_inf,
        t_eval_per_point_dae_defect_inf,
        t_eval_step_sizes,
        t_eval_thetas,
        dense_grid_100_max_alg_raw: g_alg_raw,
        dense_grid_100_max_alg_scaled: g_alg_scaled,
        dense_grid_100_max_dae_defect_inf: g_def,
        dense_grid_100_worst_t: worst_t,
        min_step_h,
        median_step_h,
        max_step_h,
    }
}

#[derive(Default, Clone, Serialize)]
struct SafeDefectSummary {
    counts_by_kind: BTreeMap<String, u64>,
    first_defect: Option<MassArithmeticDefect>,
    last_defect: Option<MassArithmeticDefect>,
}

struct InspectingMassClient {
    inner: MassDenseLuClient,
    log: Arc<Mutex<SafeDefectSummary>>,
}

impl InspectingMassClient {
    fn record_if_err(&self, res: &CoreResult<()>) {
        if res.is_err()
            && let Some(d) = self.inner.last_defect()
        {
            let mut g = self.log.lock().unwrap();
            let key = format!("{:?}", d.kind);
            *g.counts_by_kind.entry(key).or_insert(0) += 1;
            if g.first_defect.is_none() {
                g.first_defect = Some(d);
            }
            g.last_defect = Some(d);
        }
    }
}

impl StageLinearSystem for InspectingMassClient {
    fn dimension(&self) -> usize {
        self.inner.dimension()
    }
    fn linearize(
        &mut self,
        problem: &OdeProblem,
        t: f64,
        y: &[f64],
        counters: &mut WorkCounters,
    ) -> CoreResult<()> {
        let r = self.inner.linearize(problem, t, y, counters);
        self.record_if_err(&r);
        r
    }
    fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
        self.inner.begin_attempt(t, y, h)
    }
    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        let r = self.inner.factor(inv_h_gamma, counters);
        self.record_if_err(&r);
        r
    }
    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        let r = self.inner.solve_in_place(b, counters);
        self.record_if_err(&r);
        r
    }
    fn stage_mass(&self) -> Option<StageMass<'_>> {
        self.inner.stage_mass()
    }
    fn configure_step_scales(&mut self, atol: f64, atol_vector: &[f64], rtol: f64, y: &[f64]) {
        self.inner.configure_step_scales(atol, atol_vector, rtol, y);
    }
    fn set_auxiliary_rhs_scale(&mut self, scale: f64) {
        self.inner.set_auxiliary_rhs_scale(scale);
    }
    fn observe_stage_rhs_assembly(&mut self, rhs_abs_bound_quarter: &[f64]) {
        self.inner.observe_stage_rhs_assembly(rhs_abs_bound_quarter);
    }
}

#[derive(Serialize)]
struct RunEntry {
    case_id: String,
    route_label: String,
    safety_mode: String,
    driver_id: String,
    entry_point: String,
    rtol: f64,
    atol: f64,
    h_max: Option<f64>,
    interior_control: String,
    status: String,
    driver_message: String,
    linear_solve_failures: u64,
    local_error_failures: u64,
    reached_t_end: bool,
    final_time: f64,
    accepted_steps: usize,
    rejected_steps: usize,
    attempts: usize,
    rhs_evals: u64,
    jac_evals: u64,
    factorizations: u64,
    linear_solves: u64,
    wall_seconds: f64,
    states: Vec<Vec<f64>>,
    defect: Option<DenseDefectReport>,
    safe_defects: Option<SafeDefectSummary>,
}

fn record_solution(
    case: DaeCase,
    route_label: &str,
    safety_mode: &str,
    rtol: f64,
    atol: f64,
    h_max: Option<f64>,
    interior_control: &str,
    sol: &Solution,
    wall_seconds: f64,
) -> RunEntry {
    let ok = sol.status == Status::Success;
    let final_time = sol.t.last().copied().unwrap_or(case.t_span().0);
    let mut states = Vec::new();
    let defect = if ok {
        for &tk in case.t_eval() {
            if let Some(st) = sol.at(tk) {
                states.push(st);
            }
        }
        Some(compute_defect_report(case, &sol.t, &|t| sol.at(t)))
    } else {
        None
    };
    RunEntry {
        case_id: case.id().to_string(),
        route_label: route_label.to_string(),
        safety_mode: safety_mode.to_string(),
        driver_id: sol.stats.route.driver_id.to_string(),
        entry_point: sol.stats.route.entry_point.to_string(),
        rtol,
        atol,
        h_max,
        interior_control: interior_control.to_string(),
        status: format!("{:?}", sol.status),
        driver_message: sol.stats.driver_message.clone(),
        linear_solve_failures: sol.stats.counters.linear_solve_failures,
        local_error_failures: sol.stats.counters.local_error_failures,
        reached_t_end: ok,
        final_time,
        accepted_steps: sol.stats.accepted_steps,
        rejected_steps: sol.stats.rejected_steps,
        attempts: sol.stats.attempts,
        rhs_evals: sol.stats.counters.rhs_evaluations,
        jac_evals: sol.stats.counters.jacobian_builds,
        factorizations: sol.stats.counters.direct_factorizations,
        linear_solves: sol.stats.counters.direct_solve_calls,
        wall_seconds,
        states,
        defect,
        safe_defects: None,
    }
}

fn run_fast_client_direct(
    case: DaeCase,
    route_label: &str,
    safety_mode: MassSafetyMode,
    rtol: f64,
    atol: f64,
    h_max: Option<f64>,
    interior: FastInteriorControl,
    max_attempts: usize,
) -> RunEntry {
    let ode = case.build_driver_ode_no_mass().expect("ode build");
    let inner =
        MassDenseLuClient::with_safety_mode(case.dim(), &case.mass_matrix(), safety_mode)
            .expect("mass client");
    let log = Arc::new(Mutex::new(SafeDefectSummary::default()));
    let client = InspectingMassClient {
        inner,
        log: Arc::clone(&log),
    };
    let h_cap = h_max.unwrap_or(f64::MAX);
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol,
        initial_step: case.h0().min(h_cap),
        max_step: h_cap,
        max_attempts,
        ..AdaptiveStepConfig::default()
    };
    let atol_vec = vec![atol; case.dim()];
    let t0 = Instant::now();
    let res = integrate_rodas5p_fast_client_dense_observed_with_interior(
        &ode,
        Box::new(client),
        case.t_span(),
        &case.y0(),
        &adaptive,
        &atol_vec,
        interior,
    );
    let wall = t0.elapsed().as_secs_f64();
    let ic_name = match interior {
        FastInteriorControl::Off => "off",
        FastInteriorControl::WFilteredEnforce => "w-filtered-enforce",
    };
    let sm_name = match safety_mode {
        MassSafetyMode::SafeDefault => "safe_default",
        MassSafetyMode::LegacyGuard => "legacy_guard",
    };
    match res {
        Ok(dr) => {
            let ok = dr.partial.is_none();
            let segs = &dr.segments;
            let times = segs.times();
            let final_time = times.last().copied().unwrap_or(case.t_span().0);
            let n = case.dim();
            let eval_fn = |t: f64| -> Option<Vec<f64>> {
                let mut out = vec![0.0; n];
                segs.evaluate_into(t, &mut out).ok()?;
                Some(out)
            };
            let mut states = Vec::new();
            let defect = if ok {
                for &tk in case.t_eval() {
                    if let Some(st) = eval_fn(tk) {
                        states.push(st);
                    }
                }
                Some(compute_defect_report(case, times, &eval_fn))
            } else {
                None
            };
            let w = &dr.fast.observed.counters;
            RunEntry {
                case_id: case.id().to_string(),
                route_label: route_label.to_string(),
                safety_mode: sm_name.to_string(),
                driver_id: dr.fast.driver.to_string(),
                entry_point: "integrate_rodas5p_fast_client_dense_observed_with_interior".to_string(),
                rtol,
                atol,
                h_max,
                interior_control: ic_name.to_string(),
                status: if ok {
                    "Success".to_string()
                } else {
                    format!("Partial({:?})", dr.partial.as_ref().map(|p| (p.reason, p.last_failure)))
                },
                driver_message: dr.fast.observed.message.clone(),
                linear_solve_failures: w.linear_solve_failures,
                local_error_failures: w.local_error_failures,
                reached_t_end: ok,
                final_time,
                accepted_steps: dr.fast.accepted_steps,
                rejected_steps: dr.fast.rejected_steps,
                attempts: dr.fast.accepted_steps + dr.fast.rejected_steps,
                rhs_evals: w.rhs_evaluations,
                jac_evals: w.jacobian_builds,
                factorizations: w.direct_factorizations,
                linear_solves: w.direct_solve_calls,
                wall_seconds: wall,
                states,
                defect,
                safe_defects: {
                    let s = log.lock().unwrap().clone();
                    if s.counts_by_kind.is_empty() { None } else { Some(s) }
                },
            }
        }
        Err(e) => RunEntry {
            case_id: case.id().to_string(),
            route_label: route_label.to_string(),
            safety_mode: sm_name.to_string(),
            driver_id: "error".to_string(),
            entry_point: "integrate_rodas5p_fast_client_dense_observed_with_interior".to_string(),
            rtol,
            atol,
            h_max,
            interior_control: ic_name.to_string(),
            status: format!("Err({e})"),
            driver_message: e.to_string(),
            linear_solve_failures: 0,
            local_error_failures: 0,
            reached_t_end: false,
            final_time: case.t_span().0,
            accepted_steps: 0,
            rejected_steps: 0,
            attempts: 0,
            rhs_evals: 0,
            jac_evals: 0,
            factorizations: 0,
            linear_solves: 0,
            wall_seconds: wall,
            states: Vec::new(),
            defect: None,
            safe_defects: None,
        },
    }
}

fn run_piecewise_exact_endpoints(
    case: DaeCase,
    route_label: &str,
    safety_mode: MassSafetyMode,
    rtol: f64,
    atol: f64,
    h_max: Option<f64>,
    max_attempts_per_seg: usize,
) -> RunEntry {
    let ode = case.build_driver_ode_no_mass().expect("ode build");
    let t_eval = case.t_eval();
    let mut y_curr = case.y0();
    let mut states = vec![y_curr.clone()];
    let mut acc = 0usize;
    let mut rej = 0usize;
    let mut rhs = 0u64;
    let mut jac = 0u64;
    let mut fac = 0u64;
    let mut lsol = 0u64;
    let mut lin_fail = 0u64;
    let mut loc_fail = 0u64;
    let mut ok_all = true;
    let mut final_t = t_eval[0];
    let mut msg = String::from("ok");
    let sm_name = match safety_mode {
        MassSafetyMode::SafeDefault => "safe_default",
        MassSafetyMode::LegacyGuard => "legacy_guard",
    };
    let t0 = Instant::now();
    for seg in 0..(t_eval.len() - 1) {
        let client =
            MassDenseLuClient::with_safety_mode(case.dim(), &case.mass_matrix(), safety_mode)
                .expect("mass client");
        let adaptive = AdaptiveStepConfig {
            rtol,
            atol,
            initial_step: 1.0e-6_f64.min((t_eval[seg + 1] - t_eval[seg]) * 0.1),
            max_step: h_max.unwrap_or(f64::MAX),
            max_attempts: max_attempts_per_seg,
            ..AdaptiveStepConfig::default()
        };
        let atol_vec = vec![atol; case.dim()];
        match integrate_rodas5p_fast_client_dense_observed_with_interior(
            &ode,
            Box::new(client),
            (t_eval[seg], t_eval[seg + 1]),
            &y_curr,
            &adaptive,
            &atol_vec,
            FastInteriorControl::WFilteredEnforce,
        ) {
            Ok(dr) => {
                acc += dr.fast.accepted_steps;
                rej += dr.fast.rejected_steps;
                rhs += dr.fast.observed.counters.rhs_evaluations;
                jac += dr.fast.observed.counters.jacobian_builds;
                fac += dr.fast.observed.counters.direct_factorizations;
                lsol += dr.fast.observed.counters.direct_solve_calls;
                lin_fail += dr.fast.observed.counters.linear_solve_failures;
                loc_fail += dr.fast.observed.counters.local_error_failures;
                if dr.partial.is_some() {
                    ok_all = false;
                    msg = dr.fast.observed.message.clone();
                    final_t = dr.segments.times().last().copied().unwrap_or(final_t);
                    break;
                }
                let last_idx = dr.segments.len();
                y_curr = dr.segments.state(last_idx).to_vec();
                final_t = t_eval[seg + 1];
                states.push(y_curr.clone());
            }
            Err(e) => {
                ok_all = false;
                msg = e.to_string();
                break;
            }
        }
    }
    let wall = t0.elapsed().as_secs_f64();
    let mut per_raw = Vec::new();
    let mut per_scl = Vec::new();
    let mut max_raw = 0.0_f64;
    let mut max_scl = 0.0_f64;
    if ok_all {
        for (&tk, st) in t_eval.iter().zip(states.iter()) {
            let (ar, ascl, _) = case.algebraic_residual(tk, st);
            max_raw = max_raw.max(ar);
            max_scl = max_scl.max(ascl);
            per_raw.push(ar);
            per_scl.push(ascl);
        }
    }
    let defect = if ok_all {
        Some(DenseDefectReport {
            t_eval_max_alg_raw: max_raw,
            t_eval_max_alg_scaled: max_scl,
            t_eval_per_point_alg_raw: per_raw,
            t_eval_per_point_alg_scaled: per_scl,
            t_eval_max_dae_defect_inf: 0.0,
            t_eval_per_point_dae_defect_inf: vec![0.0; t_eval.len()],
            t_eval_step_sizes: vec![0.0; t_eval.len()],
            t_eval_thetas: vec![1.0; t_eval.len()],
            dense_grid_100_max_alg_raw: max_raw,
            dense_grid_100_max_alg_scaled: max_scl,
            dense_grid_100_max_dae_defect_inf: 0.0,
            dense_grid_100_worst_t: final_t,
            min_step_h: 0.0,
            median_step_h: 0.0,
            max_step_h: h_max.unwrap_or(0.0),
        })
    } else {
        None
    };
    RunEntry {
        case_id: case.id().to_string(),
        route_label: route_label.to_string(),
        safety_mode: sm_name.to_string(),
        driver_id: "rodas5p-fast-client-dense-piecewise-endpoints".to_string(),
        entry_point: "piecewise_exact_t_eval_endpoints".to_string(),
        rtol,
        atol,
        h_max,
        interior_control: "w-filtered-enforce-exact-endpoint-hits".to_string(),
        status: if ok_all {
            "Success".to_string()
        } else {
            "Failed".to_string()
        },
        driver_message: msg,
        linear_solve_failures: lin_fail,
        local_error_failures: loc_fail,
        reached_t_end: ok_all,
        final_time: final_t,
        accepted_steps: acc,
        rejected_steps: rej,
        attempts: acc + rej,
        rhs_evals: rhs,
        jac_evals: jac,
        factorizations: fac,
        linear_solves: lsol,
        wall_seconds: wall,
        states,
        defect,
        safe_defects: None,
    }
}

#[derive(Serialize)]
struct ProbeOutput {
    schema: &'static str,
    note: &'static str,
    runs: Vec<RunEntry>,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_path = if args.len() > 1 {
        PathBuf::from(&args[1])
    } else {
        PathBuf::from(
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/Q10/q10_e3_dae_probe_results.json",
        )
    };

    let mut runs: Vec<RunEntry> = Vec::new();
    let rtols = [1.0e-6, 1.0e-8, 1.0e-10, 1.0e-11, 1.0e-12];

    // 1. Primary E3_transistor_amplifier_dae (exact benchmark equation: Ue = 0.1 * sin(200*pi*t))
    let e3 = DaeCase::E3Transistor { amp: 0.1 };
    let e3_prob = e3.build_problem();
    let e3_y0 = e3.y0();

    for &rtol in &rtols {
        let atol = e3.atol_for(rtol);
        let max_steps = if rtol <= 1.0e-11 { 500_000 } else { 200_000 };
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            h0: e3.h0(),
            max_steps,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            tier: Tier::Protected,
        };

        // Route A: Rodas5p::solve (default MassFast with SafeDefault Candidate A)
        let t0 = Instant::now();
        let sol = Rodas5p::solve(&e3_prob, e3.t_span(), &e3_y0, &opts).expect("Rodas5p::solve");
        runs.push(record_solution(
            e3,
            "rodas5p_solve_default_mass_fast",
            "safe_default",
            rtol,
            atol,
            None,
            "w-filtered-enforce",
            &sol,
            t0.elapsed().as_secs_f64(),
        ));

        // Route B: VigilODE::solve_mass_fast (SafeDefault Candidate A)
        let t0 = Instant::now();
        let sol = VigilODE::solve_mass_fast(&e3_prob, e3.t_span(), &e3_y0, &opts)
            .expect("VigilODE::solve_mass_fast");
        runs.push(record_solution(
            e3,
            "vigilode_solve_mass_fast",
            "safe_default",
            rtol,
            atol,
            None,
            "w-filtered-enforce",
            &sol,
            t0.elapsed().as_secs_f64(),
        ));

        // Route C: Rodas5p::solve_row_scaled (Candidate B)
        let t0 = Instant::now();
        let sol = Rodas5p::solve_row_scaled(&e3_prob, e3.t_span(), &e3_y0, &opts)
            .expect("Rodas5p::solve_row_scaled");
        runs.push(record_solution(
            e3,
            "rodas5p_solve_row_scaled_cand_b",
            "safe_default_row_scaled",
            rtol,
            atol,
            None,
            "w-filtered-enforce",
            &sol,
            t0.elapsed().as_secs_f64(),
        ));

        // Route D: Sequential dense reference (InteriorError::Enforce -> sequential dense driver)
        let seq_opts = Options {
            interior_error: InteriorError::Enforce,
            ..opts.clone()
        };
        let t0 = Instant::now();
        let sol = Rodas5p::solve(&e3_prob, e3.t_span(), &e3_y0, &seq_opts).expect("seq dense");
        runs.push(record_solution(
            e3,
            "rodas5p_solve_sequential_enforce",
            "sequential_dense",
            rtol,
            atol,
            None,
            "enforce",
            &sol,
            t0.elapsed().as_secs_f64(),
        ));

        // Route E: Fast client direct with MassSafetyMode::LegacyGuard (unconstrained h_max)
        runs.push(run_fast_client_direct(
            e3,
            "fast_client_legacy_guard",
            MassSafetyMode::LegacyGuard,
            rtol,
            atol,
            None,
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));

        // Route F: Fast client direct with MassSafetyMode::LegacyGuard + h_max = 1e-4 forcing cap
        runs.push(run_fast_client_direct(
            e3,
            "fast_client_legacy_guard_hmax_1e4",
            MassSafetyMode::LegacyGuard,
            rtol,
            atol,
            Some(1.0e-4),
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));

        // Route G: Fast client direct with SafeDefault (unconstrained + h_max = 1e-4) to inspect exact MassArithmeticDefect
        runs.push(run_fast_client_direct(
            e3,
            "fast_client_safe_default_inspected",
            MassSafetyMode::SafeDefault,
            rtol,
            atol,
            None,
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));
        runs.push(run_fast_client_direct(
            e3,
            "fast_client_safe_default_hmax_1e4",
            MassSafetyMode::SafeDefault,
            rtol,
            atol,
            Some(1.0e-4),
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));

        // Route H: Fast client direct with LegacyGuard + InteriorError::Off
        if rtol <= 1.0e-10 {
            runs.push(run_fast_client_direct(
                e3,
                "fast_client_legacy_guard_interior_off",
                MassSafetyMode::LegacyGuard,
                rtol,
                atol,
                None,
                FastInteriorControl::Off,
                max_steps,
            ));
        }
    }

    // Ultra-high-precision exact-endpoint piecewise references on LegacyGuard at rtol=1e-11 & 1e-12 (with & without h_max=1e-4)
    runs.push(run_piecewise_exact_endpoints(
        e3,
        "piecewise_exact_endpoints_1e11_legacy_guard",
        MassSafetyMode::LegacyGuard,
        1.0e-11,
        1.0e-13,
        None,
        500_000,
    ));
    runs.push(run_piecewise_exact_endpoints(
        e3,
        "piecewise_exact_endpoints_1e11_hmax_1e4_legacy_guard",
        MassSafetyMode::LegacyGuard,
        1.0e-11,
        1.0e-13,
        Some(1.0e-4),
        500_000,
    ));
    runs.push(run_piecewise_exact_endpoints(
        e3,
        "piecewise_exact_endpoints_1e12_legacy_guard",
        MassSafetyMode::LegacyGuard,
        1.0e-12,
        1.0e-14,
        None,
        500_000,
    ));

    // Exact R2 benchmark fixture parity check (rtol=1e-10, atol=1e-12, LegacyGuard vs SafeDefault)
    runs.push(run_fast_client_direct(
        e3,
        "fast_client_legacy_guard_r2_atol_1e12",
        MassSafetyMode::LegacyGuard,
        1.0e-10,
        1.0e-12,
        None,
        FastInteriorControl::WFilteredEnforce,
        200_000,
    ));

    // 2. Secondary diagnostic: E3 with Ue = 0.4 * sin(200*pi*t) (classical 1-transistor amplitude)
    let e3_04 = DaeCase::E3Transistor { amp: 0.4 };
    let e3_04_prob = e3_04.build_problem();
    let e3_04_y0 = e3_04.y0();
    for &rtol in &[1.0e-8, 1.0e-10, 1.0e-12] {
        let atol = e3_04.atol_for(rtol);
        let max_steps = if rtol <= 1.0e-12 { 500_000 } else { 200_000 };
        let opts = Options {
            rtol,
            atol: Atol::Scalar(atol),
            h0: e3_04.h0(),
            max_steps,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            tier: Tier::Protected,
        };
        let t0 = Instant::now();
        let sol = Rodas5p::solve(&e3_04_prob, e3_04.t_span(), &e3_04_y0, &opts)
            .expect("e3_04 Rodas5p::solve");
        runs.push(record_solution(
            e3_04,
            "rodas5p_solve_default_mass_fast",
            "safe_default",
            rtol,
            atol,
            None,
            "w-filtered-enforce",
            &sol,
            t0.elapsed().as_secs_f64(),
        ));
        runs.push(run_fast_client_direct(
            e3_04,
            "fast_client_legacy_guard",
            MassSafetyMode::LegacyGuard,
            rtol,
            atol,
            None,
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));
        runs.push(run_fast_client_direct(
            e3_04,
            "fast_client_legacy_guard_hmax_1e4",
            MassSafetyMode::LegacyGuard,
            rtol,
            atol,
            Some(1.0e-4),
            FastInteriorControl::WFilteredEnforce,
            max_steps,
        ));
    }

    // 3. E1_robertson_dae and E2_akzo_nobel_dae across tolerance ladder
    for &case in &[DaeCase::E1Robertson, DaeCase::E2AkzoNobel] {
        let prob = case.build_problem();
        let y0 = case.y0();
        let hints = case.algebraic_hints();
        for &rtol in &rtols {
            let atol = case.atol_for(rtol);
            let opts = Options {
                rtol,
                atol: Atol::Scalar(atol),
                h0: case.h0(),
                max_steps: 200_000,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                tier: Tier::Protected,
            };
            let t0 = Instant::now();
            let sol = Rodas5p::solve(&prob, case.t_span(), &y0, &opts).expect("E1/E2 default");
            runs.push(record_solution(
                case,
                "rodas5p_solve_default_mass_fast",
                "safe_default",
                rtol,
                atol,
                None,
                "w-filtered-enforce",
                &sol,
                t0.elapsed().as_secs_f64(),
            ));

            let t0 = Instant::now();
            let sol =
                VigilODE::solve_mass_fast(&prob, case.t_span(), &y0, &opts).expect("E1/E2 fast");
            runs.push(record_solution(
                case,
                "vigilode_solve_mass_fast",
                "safe_default",
                rtol,
                atol,
                None,
                "w-filtered-enforce",
                &sol,
                t0.elapsed().as_secs_f64(),
            ));

            let t0 = Instant::now();
            let sol = Rodas5p::solve_row_scaled_with_hints(
                &prob,
                case.t_span(),
                &y0,
                &opts,
                hints.as_deref(),
            )
            .expect("E1/E2 row_scaled");
            runs.push(record_solution(
                case,
                "rodas5p_solve_row_scaled_cand_b",
                "safe_default_row_scaled",
                rtol,
                atol,
                None,
                "w-filtered-enforce",
                &sol,
                t0.elapsed().as_secs_f64(),
            ));

            let seq_opts = Options {
                interior_error: InteriorError::Enforce,
                ..opts.clone()
            };
            let t0 = Instant::now();
            let sol = Rodas5p::solve(&prob, case.t_span(), &y0, &seq_opts).expect("E1/E2 seq");
            runs.push(record_solution(
                case,
                "rodas5p_solve_sequential_enforce",
                "sequential_dense",
                rtol,
                atol,
                None,
                "enforce",
                &sol,
                t0.elapsed().as_secs_f64(),
            ));
        }
        runs.push(run_piecewise_exact_endpoints(
            case,
            "piecewise_exact_endpoints_1e12",
            MassSafetyMode::SafeDefault,
            1.0e-12,
            case.atol_for(1.0e-12),
            None,
            200_000,
        ));
    }

    let output = ProbeOutput {
        schema: "vigilode.rc.dag_exec.q10_e3_dae_probe.v1",
        note: "Exact benchmark E3_transistor_amplifier_dae uses Ue(t)=0.1*sin(200*pi*t) per EQUATIONS.md & models.rs; 0.4*sin(200*pi*t) also probed separately as E3_transistor_amplifier_dae_amp0p4_diag. Both SafeDefault (Candidate A) and LegacyGuard modes are probed.",
        runs,
    };

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).expect("create out parent");
    }
    fs::write(
        &out_path,
        serde_json::to_string_pretty(&output).expect("serialize probe output"),
    )
    .expect("write probe output");
    eprintln!(
        "Q10 probe completed: {} runs written to {}",
        output.runs.len(),
        out_path.display()
    );
}
