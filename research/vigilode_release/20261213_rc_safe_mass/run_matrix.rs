//! Primary 85-problem x 3-mode = 255-condition matrix driver for VIGILODE-RC-SAFE-MASS (C5).
//!
//! Compile modes:
//! - With `--cfg guard_baseline` against preserved unmodified `928f9952a` libraries:
//!   emits `guard` arm (255 rows) and verifies `unit` control bits.
//! - Without `--cfg guard_baseline` against Candidate A+B libraries:
//!   emits `unit`, `candidate_a`, and `candidate_b` arms (765 rows).
//!
//! Together both runs produce the exact preregistered 1020-row matrix.

use serde_json::json;
use std::sync::Arc;
use vigilode::{Atol, CallbackError, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, VigilODE};

const LAMBDA: f64 = 0.5894751544057045;
const C_SPLIT: f64 = 1.0 - LAMBDA;

type Fill = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> Result<(), CallbackError> + Send + Sync>;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Case {
    Tiny(u64),
    Diag,
    Block,
    Split(i32),
    Dae(i32),
    Hetero,
    Time(bool),
    Alg,
}

impl Case {
    fn h(self) -> f64 {
        if matches!(
            self,
            Self::Tiny(_) | Self::Diag | Self::Block | Self::Split(_)
        ) {
            2.0_f64.powi(-16)
        } else {
            2.0_f64.powi(-18)
        }
    }

    fn exact(self, t: f64, i: usize) -> f64 {
        match self {
            Self::Tiny(_) | Self::Diag => t,
            Self::Block => {
                if i == 1 {
                    t
                } else {
                    0.0
                }
            }
            Self::Split(_) => match i {
                0 => -C_SPLIT * t,
                1 => t,
                _ => 0.0,
            },
            Self::Dae(_) | Self::Hetero => {
                let x = 0.5 * (-t).exp();
                match i {
                    0 => x,
                    1 => x * x,
                    _ => 0.0,
                }
            }
            Self::Time(_) => 0.5 * t + 0.5 * t * t,
            Self::Alg => {
                if i < 2 {
                    0.5 * t
                } else {
                    0.0
                }
            }
        }
    }

    fn build(self, n: usize, unit: bool) -> (Problem, Vec<Option<f64>>) {
        let mut m = vec![0.0; n * n];
        let mut hints: Vec<Option<f64>> = vec![None; n];
        let mut scale = vec![1.0; n];
        if !unit {
            match self {
                Self::Tiny(k) => scale.fill(f64::from_bits(k)),
                Self::Diag => scale.fill(2.0_f64.powi(1010)),
                Self::Block => scale.fill(2.0_f64.powi(1005)),
                Self::Split(p) => {
                    scale[0] = 2.0_f64.powi(900);
                    scale[1] = 2.0_f64.powi(p);
                }
                Self::Dae(p) => scale.fill(2.0_f64.powi(p)),
                Self::Hetero => {
                    scale[0] = 2.0_f64.powi(1023);
                    scale[1] = 2.0_f64.powi(-900);
                }
                Self::Time(_) => scale.fill(2.0_f64.powi(1023)),
                Self::Alg => scale[1] = 2.0_f64.powi(1023),
            }
        }
        for (i, &a) in scale.iter().enumerate() {
            m[i * n + i] = a;
        }
        match self {
            Self::Block => {
                m[1] = scale[0];
                m[n] = scale[1];
                m[n + 1] = -scale[1];
            }
            Self::Split(_) => {
                m[1] = scale[0] * C_SPLIT;
                m[n] = scale[1];
            }
            Self::Dae(p) => {
                m[n + 1] = 0.0;
                hints[1] = Some(if unit { 1.0 } else { 2.0_f64.powi(p) });
            }
            Self::Hetero => {
                m[n + 1] = 0.0;
                hints[1] = Some(if unit { 1.0 } else { 2.0_f64.powi(-900) });
            }
            Self::Alg => {
                m[n + 1] = 0.0;
                hints[1] = Some(if unit { 1.0 } else { 2.0_f64.powi(1023) });
            }
            _ => {}
        }

        let s_f = scale.clone();
        let f: Fill = Arc::new(move |t, y, out| {
            out.fill(0.0);
            match self {
                Self::Tiny(_) | Self::Diag => out.copy_from_slice(&s_f),
                Self::Block => {
                    out[0] = s_f[0];
                    out[1] = -s_f[1];
                }
                Self::Split(_) => out[1] = s_f[1] * LAMBDA,
                Self::Dae(_) | Self::Hetero => {
                    out[0] = -s_f[0] * y[0];
                    out[1] = s_f[1] * (y[0] * y[0] - y[1]);
                }
                Self::Time(_) => out.fill(s_f[0] * (0.5 + t)),
                Self::Alg => {
                    out[0] = 0.5;
                    out[1] = s_f[1] * (y[0] - y[1]);
                }
            }
            Ok(())
        });

        let s_j = scale.clone();
        let j: Fill = Arc::new(move |_, y, jac| {
            jac.fill(0.0);
            match self {
                Self::Dae(_) | Self::Hetero => {
                    jac[0] = -s_j[0];
                    jac[n] = s_j[1] * (2.0 * y[0]);
                    jac[n + 1] = -s_j[1];
                }
                Self::Alg => {
                    jac[n] = s_j[1];
                    jac[n + 1] = -s_j[1];
                }
                _ => {}
            }
            Ok(())
        });

        let s_ft = scale;
        let p = Problem::new(n, move |t, y, out| f(t, y, out))
            .mass(m)
            .jacobian(Jacobian::dense(move |t, y, jac| j(t, y, jac)));
        let problem = match self {
            Self::Time(true) => p.time_derivative(move |_, _, out| {
                out.copy_from_slice(&s_ft);
                Ok(())
            }),
            Self::Time(false) => p,
            _ => p.autonomous(),
        };
        (problem, hints)
    }
}

fn bits_vec(xs: &[f64]) -> Vec<String> {
    xs.iter().map(|v| format!("{:016x}", v.to_bits())).collect()
}

fn eq_bits(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.to_bits() == y.to_bits())
}

fn same_solution_bits(a: &Solution, b: &Solution) -> bool {
    a.status == b.status
        && a.stats.route.driver_id == b.stats.route.driver_id
        && a.stats.route.entry_point == b.stats.route.entry_point
        && a.stats.counters == b.stats.counters
        && a.stats.attempts == b.stats.attempts
        && a.stats.accepted_steps == b.stats.accepted_steps
        && a.stats.rejected_steps == b.stats.rejected_steps
        && eq_bits(&a.t, &b.t)
        && a.y.len() == b.y.len()
        && a.y.iter().zip(&b.y).all(|(x, y)| eq_bits(x, y))
}

#[allow(clippy::too_many_arguments)]
fn emit_row(
    arm: &str,
    c: Case,
    n: usize,
    mode: &str,
    dense_output: bool,
    h: f64,
    s_default: &Solution,
    s_fast: &Solution,
    unit: &Solution,
) {
    let mut api_bit_equal = same_solution_bits(s_default, s_fast);
    let mut unit_bit_equal = same_solution_bits(s_default, unit);
    let mut max_unit_diff = 0.0_f64;

    let last_t = *s_default.t.last().expect("nonempty times");
    let reached = last_t == h;
    let success = s_default.is_success();
    assert!(!success || reached, "{arm} {c:?} n={n} mode={mode}: success without reaching target");
    assert!(
        s_default.t.iter().all(|v| v.is_finite()) && s_default.t.windows(2).all(|w| w[1] > w[0]),
        "non-monotone or non-finite time vector"
    );
    assert_eq!(s_default.y.len(), s_default.t.len());
    for st in &s_default.y {
        assert_eq!(st.len(), n);
        assert!(st.iter().all(|v| v.is_finite()));
    }

    let mut end_err = 0.0_f64;
    let mut peak_err = 0.0_f64;
    let mut constraint_err = 0.0_f64;
    let mut grid_points = 0usize;

    if success {
        let start_k = if dense_output { 0 } else { 128 };
        for k in start_k..=128 {
            let tk = h * (k as f64 / 128.0);
            let yk = s_default.at(tk).expect("default sample");
            assert_eq!(yk.len(), n);
            assert!(yk.iter().all(|v| v.is_finite()));
            api_bit_equal &= s_fast.at(tk).is_some_and(|z| eq_bits(&yk, &z));
            if let Some(uy) = unit.at(tk) {
                unit_bit_equal &= eq_bits(&yk, &uy);
                for (&a, &b) in yk.iter().zip(&uy) {
                    max_unit_diff = max_unit_diff.max((a - b).abs());
                }
            } else {
                unit_bit_equal = false;
                max_unit_diff = f64::INFINITY;
            }
            for (i, &val) in yk.iter().enumerate() {
                let err = (val - c.exact(tk, i)).abs();
                peak_err = peak_err.max(err);
                if k == 128 {
                    end_err = end_err.max(err);
                }
            }
            if matches!(c, Case::Dae(_) | Case::Hetero) {
                constraint_err = constraint_err.max((yk[1] - yk[0] * yk[0]).abs());
            } else if c == Case::Alg {
                constraint_err = constraint_err.max((yk[1] - yk[0]).abs());
            }
            grid_points += 1;
        }
    }

    let unit_semantic_equal = success && unit.is_success() && max_unit_diff <= 1.0e-12;
    let classification = if !success {
        "safe_refusal"
    } else if end_err > 1.0e-12 {
        "wrong_endpoint"
    } else if peak_err > 1.0e-12 || constraint_err > 1.0e-12 {
        "wrong_dense"
    } else if arm == "candidate_b" {
        "accurate_recovery"
    } else {
        "accurate_unscaled"
    };

    let t_bits = bits_vec(&s_default.t);
    let y_bits: Vec<Vec<String>> = s_default.y.iter().map(|st| bits_vec(st)).collect();

    println!(
        "{}",
        json!({
            "arm": arm,
            "case": format!("{c:?}"),
            "n": n,
            "mode": mode,
            "target_t": h,
            "last_t": last_t,
            "reached": reached,
            "success": success,
            "status": if success { "success" } else { "failed" },
            "driver_id": s_default.stats.route.driver_id,
            "entry_point": s_default.stats.route.entry_point,
            "attempts": s_default.stats.attempts,
            "accepted_steps": s_default.stats.accepted_steps,
            "rejected_steps": s_default.stats.rejected_steps,
            "counters": s_default.stats.counters,
            "stop": format!("{:?}", s_default.stats.stop),
            "t_bits": t_bits,
            "y_bits": y_bits,
            "grid_points": grid_points,
            "end_err": if success { Some(end_err) } else { None },
            "peak_err": if success { Some(peak_err) } else { None },
            "constraint_err": if success { Some(constraint_err) } else { None },
            "max_unit_diff": if success && unit.is_success() { Some(max_unit_diff) } else { None },
            "api_bit_equal": api_bit_equal,
            "unit_bit_equal": unit_bit_equal,
            "unit_semantic_equal": unit_semantic_equal,
            "classification": classification
        })
    );
}

fn main() {
    let mut tasks = Vec::new();
    for n in [1usize, 64, 65, 180] {
        for u in [1u64, 2, 3, 4, 8, 16, 32, 256, 4096] {
            tasks.push((n, Case::Tiny(u)));
        }
    }
    for n in [64usize, 65, 180] {
        for kind in [Case::Diag, Case::Block] {
            tasks.push((n, kind));
        }
    }
    for n in [2usize, 64, 65, 180] {
        for p in [-100, -174, -175, -200] {
            tasks.push((n, Case::Split(p)));
        }
    }
    for n in [64usize, 65, 180] {
        for p in [0, 1003, 1004, 1008, 1023] {
            tasks.push((n, Case::Dae(p)));
        }
        for kind in [Case::Hetero, Case::Time(true), Case::Time(false), Case::Alg] {
            tasks.push((n, kind));
        }
    }
    assert_eq!(tasks.len(), 85);

    for (n, c) in tasks {
        let h = c.h();
        let y0: Vec<f64> = (0..n).map(|i| c.exact(0.0, i)).collect();
        let (p_unit, _) = c.build(n, true);
        let (p_raw, hints) = c.build(n, false);

        for (mode, dense_output, interior_error) in [
            ("end", false, InteriorError::Off),
            ("off", true, InteriorError::Off),
            ("wf", true, InteriorError::WFilteredEnforce),
        ] {
            let opts = Options {
                h0: h,
                dense_output,
                interior_error,
                rtol: 1.0e-6,
                atol: Atol::Scalar(1.0e-12),
                max_steps: 8,
                ..Options::default()
            };
            let u_def = Rodas5p::solve(&p_unit, (0.0, h), &y0, &opts).expect("unit default");
            let u_fast = VigilODE::solve_mass_fast(&p_unit, (0.0, h), &y0, &opts).expect("unit fast");

            #[cfg(guard_baseline)]
            {
                let _ = &hints;
                let g_def = Rodas5p::solve(&p_raw, (0.0, h), &y0, &opts).expect("guard default");
                let g_fast =
                    VigilODE::solve_mass_fast(&p_raw, (0.0, h), &y0, &opts).expect("guard fast");
                emit_row("guard", c, n, mode, dense_output, h, &g_def, &g_fast, &u_def);
                let _ = &u_fast;
            }

            #[cfg(not(guard_baseline))]
            {
                emit_row("unit", c, n, mode, dense_output, h, &u_def, &u_fast, &u_def);

                let a_def = Rodas5p::solve(&p_raw, (0.0, h), &y0, &opts).expect("cand_a default");
                let a_fast =
                    VigilODE::solve_mass_fast(&p_raw, (0.0, h), &y0, &opts).expect("cand_a fast");
                emit_row("candidate_a", c, n, mode, dense_output, h, &a_def, &a_fast, &u_def);

                let b_def =
                    Rodas5p::solve_row_scaled_with_hints(&p_raw, (0.0, h), &y0, &opts, Some(&hints))
                        .expect("cand_b default");
                let b_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                    &p_raw,
                    (0.0, h),
                    &y0,
                    &opts,
                    Some(&hints),
                )
                .expect("cand_b fast");
                emit_row("candidate_b", c, n, mode, dense_output, h, &b_def, &b_fast, &u_def);
            }
        }
    }
}
