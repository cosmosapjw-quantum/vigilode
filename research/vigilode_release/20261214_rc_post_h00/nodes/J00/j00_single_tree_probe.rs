//! J00 Single-Tree Generic G0 Development Rehearsal Probe.
//!
//! Built directly against the integrated `J00` single source tree (`vigilode` +
//! `rodas5p-integrators` with both `H30` Safe-Mass and `M40` opt-in `composite_portfolio`).
//! Strictly development-only (`original_G0_achieved = false`, `timing_authority = diagnostic_only`,
//! `OQ-6 LOCKED`).

use std::sync::Arc;
use std::time::Instant;

use rodas5p_core::CoreResult;
use rodas5p_integrators::{
    AdaptiveStepConfig, OdeProblem, OutputSchedule, integrate_rodas5p_fast_observed,
};
use serde_json::{Value, json};
use vigilode::composite_portfolio::{
    CompositePortfolioCandidate, CompositePortfolioConfig, CompositePortfolioWorkspace,
    DiagonalShiftPreconditioner,
};

struct DevCase {
    name: &'static str,
    ode_mf: OdeProblem,
    ode_dense: OdeProblem,
    y0: Vec<f64>,
    j_diag: Vec<f64>,
    t_end: f64,
}

fn build_stiff_rd(n: usize) -> DevCase {
    let dx = 1.0 / ((n + 1) as f64);
    let coeff = 0.02 / (dx * dx);
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.25 + 0.5 * (std::f64::consts::PI * ((i + 1) as f64) * dx).sin())
        .collect();
    let j_diag: Vec<f64> = (0..n).map(|i| -2.0 * coeff - 1.5 - 2.0 * y0[i]).collect();

    let rhs = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        let drive = 0.1 * (2.0 * t).sin();
        for i in 0..n {
            let l = if i > 0 { y[i - 1] } else { 0.0 };
            let r = if i + 1 < n { y[i + 1] } else { 0.0 };
            out[i] = coeff * (l - 2.0 * y[i] + r) - 1.5 * y[i] - y[i] * y[i] + drive;
        }
        Ok(())
    });
    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let l = if i > 0 { v[i - 1] } else { 0.0 };
                let r = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = coeff * (l - 2.0 * v[i] + r) - (1.5 + 2.0 * y[i]) * v[i];
            }
            Ok(())
        },
    );
    let jac_fn = Arc::new(
        move |_t: f64, y: &[f64]| -> CoreResult<rodas5p_core::DenseMatrix> {
            let mut m = rodas5p_core::DenseMatrix::zeros(n, n);
            let s = m.as_mut_slice();
            for i in 0..n {
                if i > 0 {
                    s[i * n + (i - 1)] = coeff;
                }
                s[i * n + i] = -2.0 * coeff - 1.5 - 2.0 * y[i];
                if i + 1 < n {
                    s[i * n + (i + 1)] = coeff;
                }
            }
            Ok(m)
        },
    );
    let ode_mf = OdeProblem::new(
        "j00_stiff_rd_48",
        n,
        rhs.clone(),
        None,
        None,
        Some(jvp),
        None,
        false,
        None,
        None,
    )
    .unwrap();
    let ode_dense = OdeProblem::new(
        "j00_stiff_rd_48_ref",
        n,
        rhs,
        None,
        Some(jac_fn),
        None,
        None,
        false,
        None,
        None,
    )
    .unwrap();
    DevCase {
        name: "stiff_rd_48",
        ode_mf,
        ode_dense,
        y0,
        j_diag,
        t_end: 0.25,
    }
}

fn build_osc_stiff(n: usize) -> DevCase {
    assert_eq!(n % 2, 0);
    let pairs = n / 2;
    let mut y0 = vec![0.0_f64; n];
    let mut j_diag = vec![0.0_f64; n];
    for p in 0..pairs {
        let i = 2 * p;
        y0[i] = 0.4 + 0.1 * ((p % 5) as f64);
        y0[i + 1] = -0.2;
        if p < pairs / 2 {
            j_diag[i] = -2.0;
            j_diag[i + 1] = -2.0;
        } else {
            let damp = -800.0 - 40.0 * ((p - pairs / 2) as f64);
            j_diag[i] = damp;
            j_diag[i + 1] = damp * 0.8;
        }
    }
    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for p in 0..pairs {
            let i = 2 * p;
            if p < pairs / 2 {
                let omega = 25.0 + 4.0 * (p as f64);
                let couple = if p + 1 < pairs {
                    0.15 * y[2 * (p + 1)]
                } else {
                    0.0
                };
                out[i] = -2.0 * y[i] + omega * y[i + 1] - 0.1 * y[i].powi(3) + couple;
                out[i + 1] = -omega * y[i] - 2.0 * y[i + 1];
            } else {
                let damp = -800.0 - 40.0 * ((p - pairs / 2) as f64);
                let src = 0.5 * y[2 * (p - pairs / 2)];
                out[i] = damp * (y[i] - src) - 0.2 * y[i] * y[i];
                out[i + 1] = 0.8 * damp * (y[i + 1] - 0.5 * y[i]);
            }
        }
        Ok(())
    });
    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for p in 0..pairs {
                let i = 2 * p;
                if p < pairs / 2 {
                    let omega = 25.0 + 4.0 * (p as f64);
                    let couple = if p + 1 < pairs {
                        0.15 * v[2 * (p + 1)]
                    } else {
                        0.0
                    };
                    out[i] = (-2.0 - 0.3 * y[i] * y[i]) * v[i] + omega * v[i + 1] + couple;
                    out[i + 1] = -omega * v[i] - 2.0 * v[i + 1];
                } else {
                    let damp = -800.0 - 40.0 * ((p - pairs / 2) as f64);
                    let src_v = 0.5 * v[2 * (p - pairs / 2)];
                    out[i] = damp * (v[i] - src_v) - 0.4 * y[i] * v[i];
                    out[i + 1] = 0.8 * damp * (v[i + 1] - 0.5 * v[i]);
                }
            }
            Ok(())
        },
    );
    let jac_fn = Arc::new(
        move |_t: f64, y: &[f64]| -> CoreResult<rodas5p_core::DenseMatrix> {
            let mut m = rodas5p_core::DenseMatrix::zeros(n, n);
            let s = m.as_mut_slice();
            for p in 0..pairs {
                let i = 2 * p;
                if p < pairs / 2 {
                    let omega = 25.0 + 4.0 * (p as f64);
                    s[i * n + i] = -2.0 - 0.3 * y[i] * y[i];
                    s[i * n + (i + 1)] = omega;
                    if p + 1 < pairs {
                        s[i * n + 2 * (p + 1)] = 0.15;
                    }
                    s[(i + 1) * n + i] = -omega;
                    s[(i + 1) * n + (i + 1)] = -2.0;
                } else {
                    let damp = -800.0 - 40.0 * ((p - pairs / 2) as f64);
                    s[i * n + i] = damp - 0.4 * y[i];
                    s[i * n + 2 * (p - pairs / 2)] = -0.5 * damp;
                    s[(i + 1) * n + (i + 1)] = 0.8 * damp;
                    s[(i + 1) * n + i] = -0.4 * damp;
                }
            }
            Ok(m)
        },
    );
    let ode_mf = OdeProblem::new(
        "j00_osc_stiff_48",
        n,
        rhs.clone(),
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let ode_dense = OdeProblem::new(
        "j00_osc_stiff_48_ref",
        n,
        rhs,
        None,
        Some(jac_fn),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    DevCase {
        name: "osc_stiff_48",
        ode_mf,
        ode_dense,
        y0,
        j_diag,
        t_end: 0.25,
    }
}

fn build_nonnormal_cd(n: usize) -> DevCase {
    let sub = 13.0_f64;
    let sup = 1.0_f64;
    let diag = -14.5_f64;
    let y0: Vec<f64> = (0..n)
        .map(|i| 0.2 + 0.3 * (((i + 1) as f64) / ((n + 1) as f64)))
        .collect();
    let j_diag = vec![diag; n];
    let rhs = Arc::new(move |_t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for i in 0..n {
            let l = if i > 0 { y[i - 1] } else { 0.0 };
            let r = if i + 1 < n { y[i + 1] } else { 0.0 };
            out[i] = sub * l + diag * y[i] + sup * r - 0.25 * y[i] * y[i];
        }
        Ok(())
    });
    let jvp = Arc::new(
        move |_t: f64, y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
            for i in 0..n {
                let l = if i > 0 { v[i - 1] } else { 0.0 };
                let r = if i + 1 < n { v[i + 1] } else { 0.0 };
                out[i] = sub * l + (diag - 0.5 * y[i]) * v[i] + sup * r;
            }
            Ok(())
        },
    );
    let jac_fn = Arc::new(
        move |_t: f64, y: &[f64]| -> CoreResult<rodas5p_core::DenseMatrix> {
            let mut m = rodas5p_core::DenseMatrix::zeros(n, n);
            let s = m.as_mut_slice();
            for i in 0..n {
                if i > 0 {
                    s[i * n + (i - 1)] = sub;
                }
                s[i * n + i] = diag - 0.5 * y[i];
                if i + 1 < n {
                    s[i * n + (i + 1)] = sup;
                }
            }
            Ok(m)
        },
    );
    let ode_mf = OdeProblem::new(
        "j00_nonnormal_cd_48",
        n,
        rhs.clone(),
        None,
        None,
        Some(jvp),
        None,
        true,
        None,
        None,
    )
    .unwrap();
    let ode_dense = OdeProblem::new(
        "j00_nonnormal_cd_48_ref",
        n,
        rhs,
        None,
        Some(jac_fn),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap();
    DevCase {
        name: "nonnormal_cd_48",
        ode_mf,
        ode_dense,
        y0,
        j_diag,
        t_end: 0.25,
    }
}

fn rel_l2_err(a: &[f64], ref_y: &[f64]) -> f64 {
    let mut num = 0.0_f64;
    let mut den = 0.0_f64;
    for (&x, &r) in a.iter().zip(ref_y) {
        let d = x - r;
        num += d * d;
        den += r * r;
    }
    (num / den.max(1.0e-30)).sqrt()
}

fn median_f64(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.total_cmp(b));
    let m = xs.len();
    if m % 2 == 1 {
        xs[m / 2]
    } else {
        0.5 * (xs[m / 2 - 1] + xs[m / 2])
    }
}

fn main() {
    let cases = [build_stiff_rd(48), build_osc_stiff(48), build_nonnormal_cd(48)];
    let arms = [
        CompositePortfolioCandidate::ProtectedJfRodas5p,
        CompositePortfolioCandidate::FrgProjectionOnlyPoly1,
        CompositePortfolioCandidate::G3CompositeProj8Poly1,
        CompositePortfolioCandidate::CompositePortfolioAbstention,
    ];

    // 1. Tight dense references (rtol=1e-12, atol=1e-14)
    let mut refs: Vec<Vec<f64>> = Vec::new();
    for c in &cases {
        let ref_cfg = AdaptiveStepConfig {
            rtol: 1.0e-12,
            atol: 1.0e-14,
            initial_step: 1.0e-4,
            max_attempts: 20_000,
            ..AdaptiveStepConfig::default()
        };
        let sched = OutputSchedule::new(vec![0.0, c.t_end]).unwrap();
        let res = integrate_rodas5p_fast_observed(&c.ode_dense, (0.0, c.t_end), &c.y0, &ref_cfg, &sched)
            .unwrap();
        assert!(res.observed.success);
        refs.push(res.observed.y.last().unwrap().clone());
    }

    // 2. Smooth classical order verification (y' = -2 y + sin(t), n=8) for all 4 arms
    let n_ord = 8usize;
    let y0_ord: Vec<f64> = (0..n_ord).map(|i| 0.5 + 0.1 * (i as f64)).collect();
    let jdiag_ord = vec![-2.0_f64; n_ord];
    let rhs_ord = Arc::new(move |t: f64, y: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for i in 0..n_ord {
            out[i] = -2.0 * y[i] + (t + 0.2 * (i as f64)).sin();
        }
        Ok(())
    });
    let jvp_ord = Arc::new(move |_t: f64, _y: &[f64], v: &[f64], out: &mut [f64]| -> CoreResult<()> {
        for i in 0..n_ord {
            out[i] = -2.0 * v[i];
        }
        Ok(())
    });
    let ode_ord = OdeProblem::new(
        "j00_order_probe",
        n_ord,
        rhs_ord,
        None,
        None,
        Some(jvp_ord),
        None,
        false,
        None,
        None,
    )
    .unwrap();
    // Exact analytical solution for y' + 2y = sin(t + phi)
    let exact_ord = |t: f64| -> Vec<f64> {
        (0..n_ord)
            .map(|i| {
                let phi = 0.2 * (i as f64);
                let part = |s: f64| (2.0 * (s + phi).sin() - (s + phi).cos()) / 5.0;
                let c0 = y0_ord[i] - part(0.0);
                c0 * (-2.0 * t).exp() + part(t)
            })
            .collect()
    };
    let y_exact_ord = exact_ord(0.5);

    let mut order_map = serde_json::Map::new();
    for &arm in &arms {
        let cfg = CompositePortfolioConfig {
            linear_rtol: 1.0e-13,
            linear_atol: 1.0e-15,
            ..CompositePortfolioConfig::default()
        };
        let pc = Some(Box::new(DiagonalShiftPreconditioner::new(jdiag_ord.clone(), 0.75).unwrap()) as Box<dyn rodas5p_integrators::StagePreconditioner>);
        let mut ws = CompositePortfolioWorkspace::new(&ode_ord, arm, pc, cfg).unwrap();
        let mut errs = Vec::new();
        for steps in [8usize, 16] {
            let h = 0.5 / (steps as f64);
            let fixed = AdaptiveStepConfig {
                rtol: 1.0e3,
                atol: 1.0e3,
                initial_step: h,
                min_step: h * 0.99,
                max_step: h,
                max_attempts: steps + 4,
                ..AdaptiveStepConfig::default()
            };
            let sched = OutputSchedule::new(vec![0.0, 0.5]).unwrap();
            let run = ws.integrate_observed(&ode_ord, (0.0, 0.5), &y0_ord, &fixed, &sched).unwrap();
            assert!(run.success);
            errs.push(rel_l2_err(run.y.last().unwrap(), &y_exact_ord));
        }
        let obs_order = (errs[0] / errs[1]).log2();
        order_map.insert(arm.as_str().into(), json!({"err_8": errs[0], "err_16": errs[1], "observed_order": obs_order}));
    }

    // 3. Balanced 6-block solo CPU-8 timing & accuracy across 3 regimes (rtol = 1e-6, atol = 1e-8)
    let mut rows: Vec<Value> = Vec::new();
    let mut per_arm_speedups: std::collections::BTreeMap<&'static str, Vec<f64>> =
        std::collections::BTreeMap::new();
    let mut per_arm_step_ratios: std::collections::BTreeMap<&'static str, Vec<f64>> =
        std::collections::BTreeMap::new();

    for (ci, c) in cases.iter().enumerate() {
        let adaptive = AdaptiveStepConfig {
            rtol: 1.0e-6,
            atol: 1.0e-8,
            initial_step: 1.0e-3,
            max_attempts: 6_000,
            ..AdaptiveStepConfig::default()
        };
        let sched = OutputSchedule::new(vec![0.0, c.t_end]).unwrap();
        let cfg = CompositePortfolioConfig::default();

        let mut workspaces: Vec<CompositePortfolioWorkspace> = arms
            .iter()
            .map(|&arm| {
                let pc = Some(
                    Box::new(DiagonalShiftPreconditioner::new(c.j_diag.clone(), 0.75).unwrap())
                        as Box<dyn rodas5p_integrators::StagePreconditioner>,
                );
                CompositePortfolioWorkspace::new(&c.ode_mf, arm, pc, cfg).unwrap()
            })
            .collect();

        // Warmup once per arm
        for ws in &mut workspaces {
            let r = ws.integrate_observed(&c.ode_mf, (0.0, c.t_end), &c.y0, &adaptive, &sched).unwrap();
            assert!(r.success);
        }

        let mut arm_times: Vec<Vec<f64>> = vec![Vec::new(); arms.len()];
        let mut arm_meta: Vec<Option<Value>> = vec![None; arms.len()];

        for block in 0..6usize {
            for offset in 0..arms.len() {
                let ai = (block + offset) % arms.len();
                let t0 = Instant::now();
                let run = workspaces[ai]
                    .integrate_observed(&c.ode_mf, (0.0, c.t_end), &c.y0, &adaptive, &sched)
                    .unwrap();
                let us = (t0.elapsed().as_nanos() as f64) / 1000.0;
                assert!(run.success);
                arm_times[ai].push(us);
                if arm_meta[ai].is_none() {
                    let err = rel_l2_err(run.y.last().unwrap(), &refs[ci]);
                    arm_meta[ai] = Some(json!({
                        "case": c.name,
                        "arm": arms[ai].as_str(),
                        "rel_l2_err": err,
                        "accepted_steps": run.accepted_steps,
                        "jacobian_builds": run.counters.jacobian_builds,
                        "nonlinear_iterations": run.counters.nonlinear_iterations,
                        "jvp_calls": run.counters.jvp_calls,
                        "pc_apps": run.pc_apps,
                        "critical_depth_median": run.critical_depth_median,
                        "fallback_steps": run.fallback_steps,
                        "receipt": run.receipt,
                    }));
                }
            }
        }

        let base_us = median_f64(arm_times[0].clone());
        let base_steps = arm_meta[0].as_ref().unwrap()["accepted_steps"].as_u64().unwrap() as f64;
        for ai in 0..arms.len() {
            let med_us = median_f64(arm_times[ai].clone());
            let speedup = base_us / med_us;
            let steps = arm_meta[ai].as_ref().unwrap()["accepted_steps"].as_u64().unwrap() as f64;
            let step_ratio = steps / base_steps;
            per_arm_speedups.entry(arms[ai].as_str()).or_default().push(speedup);
            per_arm_step_ratios.entry(arms[ai].as_str()).or_default().push(step_ratio);
            let mut m = arm_meta[ai].take().unwrap();
            m["median_us"] = json!(med_us);
            m["speedup_vs_protected"] = json!(speedup);
            m["step_ratio_vs_protected"] = json!(step_ratio);
            rows.push(m);
        }
    }

    let mut summary = serde_json::Map::new();
    for &arm in &arms {
        let name = arm.as_str();
        let med_sp = median_f64(per_arm_speedups[name].clone());
        let max_sr = per_arm_step_ratios[name].iter().copied().fold(0.0_f64, f64::max);
        let ord = order_map[name]["observed_order"].as_f64().unwrap();
        let all_dev_g0 = med_sp >= 1.15 && max_sr <= 1.20 && ord >= 4.8;
        summary.insert(
            name.into(),
            json!({
                "median_wall_speedup": med_sp,
                "max_step_ratio": max_sr,
                "observed_order": ord,
                "dev_g0_7_of_7_pass": all_dev_g0,
            }),
        );
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "schema": "vigilode-j00-single-tree-portfolio-rehearsal-v1",
            "development_rehearsal_only": true,
            "original_G0_achieved": false,
            "timing_authority": "diagnostic_only",
            "oq6_locked": true,
            "order_checks": order_map,
            "summary": summary,
            "rows": rows,
        }))
        .unwrap()
    );
}
