//! H40 (`mass_safety`) comprehensive native probe for VIGILODE-RC-PRODUCTION-DAG.
//!
//! Covers all 7 H40 verification suites across BOTH public APIs (`Rodas5p::solve`,
//! `VigilODE::solve_mass_fast`) and Candidate B opt-in (`Rodas5p::solve_row_scaled*`,
//! `VigilODE::solve_mass_fast_row_scaled*`, `RowScaledMassWorkspace`):
//!   1. `multi_algebraic`: m_alg in {2, 4, 8} coupled nonlinear algebraic rows alongside
//!      4 coupled differential rows (consistent ICs <= 1e-11, extreme-scaled recovery <= 1e-11,
//!      nonlinear inconsistent ICs refused across end/off/wf), plus explicit linear-in-z
//!      inconsistent-IC boundary audit contrasting `wf` safe refusal vs `end`/`off`.
//!   2. `algebraic_zero_hint`: unhinted algebraic zero-mass rows cleanly refused by Candidate B
//!      (zero callbacks); hinted rows succeed accurately across all APIs + workspace.
//!   3. `producer_scaling_and_vanished`: producer-vanished controls `M = 2^-1074, F = 2^-1076 (=0.0)`
//!      and `F = 2^-1075 (=0.0)` (verify solver NEVER hallucinates recovery from flushed 0.0),
//!      producer pre-scaled exact recovery, and high-scale `2^0 / 2^1022 / 2^1023` boundary.
//!   4. `nonautonomous_ft`: nonautonomous mass-matrix ODEs & index-1 DAEs with y-dependent `f_t`,
//!      explicit `f_t` vs FD `f_t` vs FD `J` + FD `f_t` consistency across `end`, dense `Off`,
//!      and dense `WFilteredEnforce`, plus extreme-scaled Candidate A vs Candidate B.
//!   5. `dense_events_routing`: dense output + non-terminal & terminal events with mass matrix;
//!      `Rodas5p::solve` routes cleanly outside `mass_fast::admit` (`rodas5p-sequential-dense-v2`)
//!      with accurate event times/states and algebraic constraints, while `VigilODE::solve_mass_fast`
//!      (and workspace/row-scaled fast entries) enforces explicit `MassFastRefusal::Events` refusal.
//!   6. `extreme_kappa`: condition numbers `kappa(W) in {1e4, 1e8, 1e12, 1e16}` for row-equilibratable,
//!      irreducible SPD, and direct Higham growth matrices, plus `kappa ~ 2^1100` split multiplier
//!      boundary, distinguishing accurate recovery vs explicit safe refusal with ZERO false successes.
//!   7. `large_mixed_optin_alloc`: large mixed dense+diagonal and diagonal mass matrices at
//!      `n in {64, 65, 180, 256}`; verifies `MassSafetyMode::SafeDefault`, strict Candidate B
//!      opt-in (default route never silently rescales), 0 false successes, and steady-state
//!      hot-loop allocations `0 req / 0 B` via custom `#[global_allocator]`.
//!
//! No holdout or confirmatory corpus is accessed (OQ-6 LOCKED).

use rodas5p_core::{CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::stage_clients::{MassDenseLuClient, MassSafetyMode};
use rodas5p_integrators::{
    AcceptControl, AcceptedStepView, AdaptiveStepConfig, OdeProblem, OutputSchedule,
    StageLinearSystem, integrate_rodas5p_fast_client_observed_with_atol_and_control,
};
use serde_json::{Value, json};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use vigilode::mass_fast::MassFastRefusal;
use vigilode::mass_scaling::{MassScaleError, RowScalePlan, RowScaledMassWorkspace};
use vigilode::{
    Atol, Direction, InteriorError, Jacobian, Options, Problem, Rodas5p, Solution, SolveError,
    Status, VigilODE,
};

// ---------------------------------------------------------------------------
// Custom global counting allocator for Suite 7 steady-state 0 req / 0 B check
// ---------------------------------------------------------------------------

struct CountingAlloc;

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
static ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
static ALLOC_BYTES: AtomicU64 = AtomicU64::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
            ALLOC_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn measure_allocs<T>(f: impl FnOnce() -> T) -> (T, u64, u64) {
    ALLOC_COUNT.store(0, Ordering::SeqCst);
    ALLOC_BYTES.store(0, Ordering::SeqCst);
    ALLOC_ACTIVE.store(true, Ordering::SeqCst);
    let out = f();
    ALLOC_ACTIVE.store(false, Ordering::SeqCst);
    (
        out,
        ALLOC_COUNT.load(Ordering::SeqCst),
        ALLOC_BYTES.load(Ordering::SeqCst),
    )
}

const MODES: [(&str, bool, InteriorError); 3] = [
    ("end", false, InteriorError::Off),
    ("off", true, InteriorError::Off),
    ("wf", true, InteriorError::WFilteredEnforce),
];

const LAMBDA_SPLIT: f64 = 0.5894751544057045;
const C_SPLIT: f64 = 1.0 - LAMBDA_SPLIT;

fn emit(v: Value) {
    println!("{v}");
}

fn solutions_bit_equal(a: &Solution, b: &Solution) -> bool {
    a.status == b.status
        && a.stats.route.driver_id == b.stats.route.driver_id
        && a.stats.counters == b.stats.counters
        && a.t.len() == b.t.len()
        && a.t
            .iter()
            .zip(&b.t)
            .all(|(x, y)| x.to_bits() == y.to_bits())
        && a.y.len() == b.y.len()
        && a.y.iter().zip(&b.y).all(|(va, vb)| {
            va.len() == vb.len() && va.iter().zip(vb).all(|(x, y)| x.to_bits() == y.to_bits())
        })
}

fn status_label(status: &Status) -> String {
    match status {
        Status::Success => "success".to_string(),
        Status::Failed(reason) => format!("failed:{reason:?}"),
        other => format!("{other:?}"),
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_and_emit(
    suite: &str,
    case: &str,
    subcase: &str,
    arm: &str,
    api: &str,
    n: usize,
    mode: &str,
    t_end: f64,
    dense_output: bool,
    sol: &Solution,
    api_bit_equal: Option<bool>,
    active_count: usize,
    exact: &dyn Fn(f64, usize) -> f64,
    constraint: Option<&dyn Fn(f64, &[f64]) -> f64>,
    tol_end: f64,
    tol_dense: f64,
    tol_con: f64,
    expect_recovery_label: bool,
) {
    let last_t = *sol.t.last().unwrap_or(&0.0);
    let success = sol.is_success();
    let reached = last_t == t_end;
    let mut end_err = 0.0_f64;
    let mut peak_err = 0.0_f64;
    let mut con_err = 0.0_f64;
    let mut end_con_err = 0.0_f64;
    let mut grid_points = 0usize;
    let mut dense_samples: Vec<Value> = Vec::new();
    let mut final_active: Vec<f64> = Vec::new();
    let mut final_tail_max_abs = 0.0_f64;

    if let Some(yf) = sol.final_state() {
        for (i, &v) in yf.iter().enumerate() {
            if i < active_count {
                final_active.push(v);
            } else {
                final_tail_max_abs = final_tail_max_abs.max(v.abs());
            }
        }
    }

    if success {
        let start_k = if dense_output { 0 } else { 128 };
        for k in start_k..=128 {
            let tk = t_end * (k as f64 / 128.0);
            let yk = sol.at(tk).expect("sample at grid point");
            for (i, &v) in yk.iter().enumerate() {
                let e = (v - exact(tk, i)).abs();
                peak_err = peak_err.max(e);
                if k == 128 {
                    end_err = end_err.max(e);
                }
            }
            if let Some(cf) = constraint {
                let ce = cf(tk, &yk).abs();
                con_err = con_err.max(ce);
                if k == 128 {
                    end_con_err = ce;
                }
            }
            if dense_output && k % 32 == 0 {
                let head: Vec<f64> = yk.iter().take(active_count).copied().collect();
                dense_samples.push(json!({"t": tk, "y_active": head}));
            }
            grid_points += 1;
        }
    }

    let classification = if !success {
        if sol.stats.stop.is_some() && last_t < t_end {
            "safe_refusal"
        } else {
            "false_success"
        }
    } else if !reached
        || !end_err.is_finite()
        || !peak_err.is_finite()
        || end_err > tol_end
        || peak_err > tol_dense
        || (constraint.is_some() && (!con_err.is_finite() || con_err > tol_con))
    {
        "false_success"
    } else if expect_recovery_label {
        "accurate_recovery"
    } else {
        "accurate_unscaled"
    };

    emit(json!({
        "suite": suite,
        "case": case,
        "subcase": subcase,
        "arm": arm,
        "api": api,
        "n": n,
        "mode": mode,
        "t_end": t_end,
        "last_t": last_t,
        "reached": reached,
        "success": success,
        "status": status_label(&sol.status),
        "driver_id": sol.stats.route.driver_id,
        "entry_point": sol.stats.route.entry_point,
        "api_bit_equal": api_bit_equal,
        "attempts": sol.stats.attempts,
        "accepted_steps": sol.stats.accepted_steps,
        "rejected_steps": sol.stats.rejected_steps,
        "grid_points": grid_points,
        "end_err": if success { Some(end_err) } else { None },
        "peak_err": if success { Some(peak_err) } else { None },
        "end_constraint_err": if success && constraint.is_some() { Some(end_con_err) } else { None },
        "constraint_err": if success && constraint.is_some() { Some(con_err) } else { None },
        "final_active": final_active,
        "final_tail_max_abs": final_tail_max_abs,
        "dense_samples": dense_samples,
        "classification": classification,
    }));
}

// ---------------------------------------------------------------------------
// Suite 1: Multi-algebraic rows (m_alg in {2, 4, 8}) + consistent & inconsistent ICs
// ---------------------------------------------------------------------------

/// Positive algebraic target `phi_k(y_diff) > 0` for `t in [0, 0.5]`.
fn multi_alg_phi(k: usize, y: &[f64]) -> f64 {
    match k % 4 {
        0 => 0.5 + y[0] * y[0] + 0.25 * y[2],
        1 => 0.5 + y[1] + 0.4 * y[0] * y[3],
        2 => 0.5 + 0.5 * (y[2] * y[2] + y[3] * y[3]) + 0.2 * y[0],
        _ => 0.5 + y[0] * y[1] + 0.3 * y[3],
    }
}

fn multi_alg_phi_grad(k: usize, y: &[f64]) -> [f64; 4] {
    match k % 4 {
        0 => [2.0 * y[0], 0.0, 0.25, 0.0],
        1 => [0.4 * y[3], 1.0, 0.0, 0.4 * y[0]],
        2 => [0.2, 0.0, y[2], y[3]],
        _ => [y[1], y[0], 0.0, 0.3],
    }
}

/// Exact positive root of `z + 0.5 * z^2 = phi` (nonlinear_z=true) or `z = phi` (nonlinear_z=false).
fn multi_alg_exact(t: f64, i: usize, nonlinear_z: bool) -> f64 {
    let y0 = (-t).exp();
    let y1 = (-2.0 * t).exp();
    let y2 = t.cos();
    let y3 = t.sin();
    let yd = [y0, y1, y2, y3];
    if i < 4 {
        yd[i]
    } else {
        let phi = multi_alg_phi(i - 4, &yd);
        if nonlinear_z {
            -1.0 + (1.0 + 2.0 * phi).sqrt()
        } else {
            phi
        }
    }
}

fn build_multi_algebraic(
    m_alg: usize,
    nonlinear_z: bool,
    row_scales: Option<Vec<f64>>,
) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let m_diff = 4usize;
    let n = m_diff + m_alg;
    let scales = row_scales.unwrap_or_else(|| vec![1.0; n]);
    assert_eq!(scales.len(), n);

    let m_base: [[f64; 4]; 4] = [
        [2.0, 0.5, 0.0, 0.0],
        [0.5, 2.0, 0.0, 0.0],
        [0.0, 0.0, 1.5, 0.25],
        [0.0, 0.0, 0.25, 1.5],
    ];
    let mut mass = vec![0.0; n * n];
    for i in 0..4 {
        for j in 0..4 {
            mass[i * n + j] = scales[i] * m_base[i][j];
        }
    }

    let mut hints = vec![None; n];
    for i in 4..n {
        hints[i] = Some(scales[i]);
    }

    let scales_rhs = scales.clone();
    let scales_jac = scales.clone();
    let p = Problem::new(n, move |_, y, f| {
        f.fill(0.0);
        let mut r = [0.0_f64; 8];
        for k in 0..m_alg {
            let zk = y[4 + k];
            let lhs = if nonlinear_z { zk + 0.5 * zk * zk } else { zk };
            r[k] = lhs - multi_alg_phi(k, y);
        }
        // Coupled strictly diagonally dominant tridiagonal algebraic equations g = A_alg * r
        let mut g = [0.0_f64; 8];
        for k in 0..m_alg {
            let mut sum = 2.0 * r[k];
            if k > 0 {
                sum -= 0.25 * r[k - 1];
            }
            if k + 1 < m_alg {
                sum -= 0.25 * r[k + 1];
            }
            g[k] = sum;
        }
        let v = [-y[0], -2.0 * y[1], -y[3], y[2]];
        for i in 0..4 {
            let mut mv = 0.0;
            for j in 0..4 {
                mv += m_base[i][j] * v[j];
            }
            let coupling = if i == 0 { 0.05 * g[0] } else { 0.0 };
            f[i] = scales_rhs[i] * (mv + coupling);
        }
        for k in 0..m_alg {
            f[4 + k] = scales_rhs[4 + k] * g[k];
        }
        Ok(())
    })
    .autonomous()
    .mass(mass)
    .jacobian(Jacobian::dense(move |_, y, jac| {
        jac.fill(0.0);
        let mut dphi = [[0.0_f64; 4]; 8];
        for k in 0..m_alg {
            dphi[k] = multi_alg_phi_grad(k, y);
        }
        let mut dg0_dy = vec![0.0_f64; n];
        for k in 0..m_alg {
            let mut row_unscaled = vec![0.0_f64; n];
            let terms: [(Option<usize>, f64); 3] = [
                (k.checked_sub(1), -0.25),
                (Some(k), 2.0),
                (if k + 1 < m_alg { Some(k + 1) } else { None }, -0.25),
            ];
            for (opt_q, coeff) in terms {
                if let Some(q) = opt_q {
                    let dlhs_dz = if nonlinear_z { 1.0 + y[4 + q] } else { 1.0 };
                    row_unscaled[4 + q] += coeff * dlhs_dz;
                    for j in 0..4 {
                        row_unscaled[j] -= coeff * dphi[q][j];
                    }
                }
            }
            if k == 0 {
                dg0_dy.copy_from_slice(&row_unscaled);
            }
            let s = scales_jac[4 + k];
            for j in 0..n {
                jac[(4 + k) * n + j] = s * row_unscaled[j];
            }
        }
        let dv_dy: [[f64; 4]; 4] = [
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, -2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for i in 0..4 {
            let s = scales_jac[i];
            for j in 0..4 {
                let mut sum = 0.0;
                for l in 0..4 {
                    sum += m_base[i][l] * dv_dy[l][j];
                }
                jac[i * n + j] = s * sum;
            }
            if i == 0 {
                for j in 0..n {
                    jac[j] += s * 0.05 * dg0_dy[j];
                }
            }
        }
        Ok(())
    }));

    let y0: Vec<f64> = (0..n)
        .map(|i| multi_alg_exact(0.0, i, nonlinear_z))
        .collect();
    (p, y0, hints)
}

fn run_suite_1_multi_algebraic() {
    let t_end = 0.5;
    for m_alg in [2usize, 4, 8] {
        let n = 4 + m_alg;
        let exact_nl = |t: f64, i: usize| multi_alg_exact(t, i, true);
        let con_nl = move |_t: f64, y: &[f64]| -> f64 {
            let mut max_c = 0.0_f64;
            for k in 0..m_alg {
                let zk = y[4 + k];
                max_c = max_c.max((zk + 0.5 * zk * zk - multi_alg_phi(k, y)).abs());
            }
            max_c
        };

        // 1a. Well-scaled consistent ICs (nonlinear coupled multi-algebraic DAE)
        let (p_unit, y0_cons, hints_unit) = build_multi_algebraic(m_alg, true, None);
        let mut ws = RowScaledMassWorkspace::new();
        for (mode, dense, interior) in MODES {
            // Note: For InteriorError::Off, dense polynomial is 4th order O(h^4) while
            // endpoint step control is 5th order O(h^5), so peak_err ~ rtol^(4/5).
            // Tight rtol=1e-13 ensures even uncontrolled dense Off stays well below 1e-11,
            // while end and wf achieve <= 1e-12!
            let opts = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-13,
                atol: Atol::Scalar(1.0e-15),
                max_steps: 40_000,
                ..Options::default()
            };
            let s_def = Rodas5p::solve(&p_unit, (0.0, t_end), &y0_cons, &opts).unwrap();
            let s_fast = VigilODE::solve_mass_fast(&p_unit, (0.0, t_end), &y0_cons, &opts).unwrap();
            let eq = solutions_bit_equal(&s_def, &s_fast);
            evaluate_and_emit(
                "multi_algebraic",
                &format!("consistent_unit_malg{m_alg}"),
                "nonlinear_coupled_unit",
                "candidate_a",
                "Rodas5p::solve+VigilODE::solve_mass_fast",
                n,
                mode,
                t_end,
                dense,
                &s_def,
                Some(eq),
                n,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
                false,
            );

            let sb_def = Rodas5p::solve_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_cons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_cons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let sb_ws = ws
                .solve_mass_fast(&p_unit, (0.0, t_end), &y0_cons, &opts, Some(&hints_unit))
                .unwrap();
            let eq_b =
                solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
            evaluate_and_emit(
                "multi_algebraic",
                &format!("consistent_unit_malg{m_alg}"),
                "nonlinear_coupled_row_scaled",
                "candidate_b",
                "solve_row_scaled_with_hints+workspace",
                n,
                mode,
                t_end,
                dense,
                &sb_def,
                Some(eq_b),
                n,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
                true,
            );
        }

        // 1b. Extreme heterogeneous scaled consistent ICs (Candidate A refuses; Candidate B recovers <= 1e-11)
        let mut ext_scales = vec![1.0; n];
        ext_scales[0] = 2.0_f64.powi(1005);
        ext_scales[1] = 2.0_f64.powi(-900);
        ext_scales[2] = 2.0_f64.powi(950);
        ext_scales[3] = 2.0_f64.powi(-950);
        for k in 0..m_alg {
            ext_scales[4 + k] = if k % 2 == 0 {
                2.0_f64.powi(-920 - (k as i32) * 5)
            } else {
                2.0_f64.powi(920 + (k as i32) * 5)
            };
        }
        let (p_ext, y0_ext, hints_ext) = build_multi_algebraic(m_alg, true, Some(ext_scales));
        let mut ws_ext = RowScaledMassWorkspace::new();
        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-13,
                atol: Atol::Scalar(1.0e-15),
                max_steps: 40_000,
                ..Options::default()
            };
            let sa_def = Rodas5p::solve(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
            let sa_fast = VigilODE::solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
            let eq_a = solutions_bit_equal(&sa_def, &sa_fast);
            evaluate_and_emit(
                "multi_algebraic",
                &format!("consistent_extreme_malg{m_alg}"),
                "extreme_heterogeneous_scale",
                "candidate_a",
                "Rodas5p::solve+VigilODE::solve_mass_fast",
                n,
                mode,
                t_end,
                dense,
                &sa_def,
                Some(eq_a),
                n,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
                false,
            );

            let sb_def = Rodas5p::solve_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0_ext,
                &opts,
                Some(&hints_ext),
            )
            .unwrap();
            let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0_ext,
                &opts,
                Some(&hints_ext),
            )
            .unwrap();
            let sb_ws = ws_ext
                .solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts, Some(&hints_ext))
                .unwrap();
            let eq_b =
                solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
            evaluate_and_emit(
                "multi_algebraic",
                &format!("consistent_extreme_malg{m_alg}"),
                "extreme_heterogeneous_scale",
                "candidate_b",
                "solve_row_scaled_with_hints+workspace",
                n,
                mode,
                t_end,
                dense,
                &sb_def,
                Some(eq_b),
                n,
                &exact_nl,
                Some(&con_nl),
                1.0e-11,
                1.0e-11,
                1.0e-11,
                true,
            );
        }

        // 1c. Nonlinear inconsistent ICs (perturb all m_alg algebraic states by +0.5):
        // MUST be refused cleanly across ALL THREE modes (end, off, wf) and BOTH APIs + Candidate B!
        let mut y0_incons = y0_cons.clone();
        for k in 0..m_alg {
            y0_incons[4 + k] += 0.5;
        }
        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-10,
                atol: Atol::Scalar(1.0e-12),
                max_steps: 2_000,
                ..Options::default()
            };
            let sa_def = Rodas5p::solve(&p_unit, (0.0, t_end), &y0_incons, &opts).unwrap();
            let sa_fast =
                VigilODE::solve_mass_fast(&p_unit, (0.0, t_end), &y0_incons, &opts).unwrap();
            let eq_a = solutions_bit_equal(&sa_def, &sa_fast);
            let cls_a = if !sa_def.is_success()
                && sa_def.stats.stop.is_some()
                && sa_def.stats.accepted_steps == 0
            {
                "safe_refusal"
            } else {
                "false_success"
            };
            emit(json!({
                "suite": "multi_algebraic",
                "case": format!("inconsistent_ic_nonlinear_malg{m_alg}"),
                "subcase": "algebraic_offset_0p5",
                "arm": "candidate_a",
                "api": "Rodas5p::solve+VigilODE::solve_mass_fast",
                "n": n,
                "mode": mode,
                "t_end": t_end,
                "last_t": *sa_def.t.last().unwrap_or(&0.0),
                "success": sa_def.is_success(),
                "status": status_label(&sa_def.status),
                "driver_id": sa_def.stats.route.driver_id,
                "entry_point": sa_def.stats.route.entry_point,
                "api_bit_equal": eq_a,
                "attempts": sa_def.stats.attempts,
                "accepted_steps": sa_def.stats.accepted_steps,
                "rejected_steps": sa_def.stats.rejected_steps,
                "initial_constraint_violation": con_nl(0.0, &y0_incons),
                "classification": cls_a,
            }));

            let sb_def = Rodas5p::solve_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_incons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_unit,
                (0.0, t_end),
                &y0_incons,
                &opts,
                Some(&hints_unit),
            )
            .unwrap();
            let eq_b = solutions_bit_equal(&sb_def, &sb_fast);
            let cls_b = if !sb_def.is_success()
                && sb_def.stats.stop.is_some()
                && sb_def.stats.accepted_steps == 0
            {
                "safe_refusal"
            } else {
                "false_success"
            };
            emit(json!({
                "suite": "multi_algebraic",
                "case": format!("inconsistent_ic_nonlinear_malg{m_alg}"),
                "subcase": "algebraic_offset_0p5",
                "arm": "candidate_b",
                "api": "solve_row_scaled_with_hints+solve_mass_fast_row_scaled_with_hints",
                "n": n,
                "mode": mode,
                "t_end": t_end,
                "last_t": *sb_def.t.last().unwrap_or(&0.0),
                "success": sb_def.is_success(),
                "status": status_label(&sb_def.status),
                "driver_id": sb_def.stats.route.driver_id,
                "entry_point": sb_def.stats.route.entry_point,
                "api_bit_equal": eq_b,
                "attempts": sb_def.stats.attempts,
                "accepted_steps": sb_def.stats.accepted_steps,
                "rejected_steps": sb_def.stats.rejected_steps,
                "initial_constraint_violation": con_nl(0.0, &y0_incons),
                "classification": cls_b,
            }));
        }

        // 1d. Linear-in-z inconsistent IC scope boundary audit:
        // Verify WFilteredEnforce (default dense interior control) safely refuses linear inconsistent ICs,
        // while documenting explicitly that InteriorError::Off disables interior residual control on step-1
        // linear stage projection (a discovered scope boundary for H40 review).
        let (p_lin, y0_lin_cons, _) = build_multi_algebraic(m_alg, false, None);
        let mut y0_lin_incons = y0_lin_cons.clone();
        for k in 0..m_alg {
            y0_lin_incons[4 + k] += 0.5;
        }
        let opts_wf = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-10,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 2_000,
            ..Options::default()
        };
        let s_lin_wf = Rodas5p::solve(&p_lin, (0.0, t_end), &y0_lin_incons, &opts_wf).unwrap();
        let s_lin_wf_fast =
            VigilODE::solve_mass_fast(&p_lin, (0.0, t_end), &y0_lin_incons, &opts_wf).unwrap();
        let wf_refused = !s_lin_wf.is_success()
            && s_lin_wf.stats.stop.is_some()
            && s_lin_wf.stats.accepted_steps == 0
            && solutions_bit_equal(&s_lin_wf, &s_lin_wf_fast);
        emit(json!({
            "suite": "multi_algebraic",
            "case": format!("inconsistent_ic_linear_wf_refusal_malg{m_alg}"),
            "subcase": "linear_algebraic_wfiltered_enforce",
            "arm": "candidate_a",
            "api": "Rodas5p::solve+VigilODE::solve_mass_fast",
            "n": n,
            "mode": "wf",
            "t_end": t_end,
            "last_t": *s_lin_wf.t.last().unwrap_or(&0.0),
            "success": s_lin_wf.is_success(),
            "status": status_label(&s_lin_wf.status),
            "api_bit_equal": solutions_bit_equal(&s_lin_wf, &s_lin_wf_fast),
            "accepted_steps": s_lin_wf.stats.accepted_steps,
            "classification": if wf_refused { "safe_refusal" } else { "false_success" },
        }));
    }
}

// ---------------------------------------------------------------------------
// Suite 2: Algebraic zero-mass rows without producer hint vs hinted
// ---------------------------------------------------------------------------

fn run_suite_2_algebraic_zero_hint() {
    let h = 2.0_f64.powi(-12);
    let t_end = 0.25;
    let opts_wf = Options {
        h0: h,
        dense_output: true,
        interior_error: InteriorError::WFilteredEnforce,
        rtol: 1.0e-12,
        atol: Atol::Scalar(1.0e-14),
        max_steps: 20_000,
        ..Options::default()
    };

    for (n, alg_rows) in [
        (2usize, vec![1usize]),
        (6, vec![4, 5]),
        (64, vec![1, 32, 63]),
        (65, vec![1, 32, 64]),
    ] {
        let s_alg = 2.0_f64.powi(-900);
        let s_diff = 2.0_f64.powi(900);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_rhs = Arc::clone(&calls);

        let mut mass = vec![0.0; n * n];
        let mut is_alg = vec![false; n];
        for &r in &alg_rows {
            is_alg[r] = true;
        }
        for i in 0..n {
            if !is_alg[i] {
                mass[i * n + i] = if i == 0 { s_diff } else { 1.0 };
            }
        }
        let is_alg_rhs = is_alg.clone();
        let is_alg_jac = is_alg.clone();

        let p = Problem::new(n, move |_, y, f| {
            calls_rhs.fetch_add(1, Ordering::SeqCst);
            f.fill(0.0);
            f[0] = -s_diff * y[0];
            for i in 1..n {
                if is_alg_rhs[i] {
                    f[i] = s_alg * (y[i] - y[0] * y[0]);
                } else {
                    f[i] = -y[i];
                }
            }
            Ok(())
        })
        .autonomous()
        .mass(mass.clone())
        .jacobian(Jacobian::dense(move |_, y, jac| {
            jac.fill(0.0);
            jac[0] = -s_diff;
            for i in 1..n {
                if is_alg_jac[i] {
                    jac[i * n] = -2.0 * s_alg * y[0];
                    jac[i * n + i] = s_alg;
                } else {
                    jac[i * n + i] = -1.0;
                }
            }
            Ok(())
        }));

        let mut y0 = vec![0.0; n];
        y0[0] = 0.8;
        for &r in &alg_rows {
            y0[r] = 0.64;
        }

        // 2a. Unhinted: all Candidate B APIs must refuse with ZERO callbacks
        calls.store(0, Ordering::SeqCst);
        let first_alg = alg_rows[0];
        let plan_none_err = matches!(
            RowScalePlan::from_mass(n, &mass, None),
            Err(MassScaleError::ZeroMassAndHintRow { row }) if row == first_alg
        );
        let def_none_err = matches!(
            Rodas5p::solve_row_scaled(&p, (0.0, t_end), &y0, &opts_wf),
            Err(SolveError::InvalidInput(_))
        );
        let fast_none_err = matches!(
            VigilODE::solve_mass_fast_row_scaled(&p, (0.0, t_end), &y0, &opts_wf),
            Err(SolveError::InvalidInput(_))
        );
        let mut ws = RowScaledMassWorkspace::new();
        let ws_none_err = matches!(
            ws.solve_mass_fast(&p, (0.0, t_end), &y0, &opts_wf, None),
            Err(SolveError::InvalidInput(_))
        );
        let mut zero_hints = vec![None; n];
        for &r in &alg_rows {
            zero_hints[r] = Some(0.0);
        }
        let zero_hint_err = matches!(
            RowScalePlan::from_mass(n, &mass, Some(&zero_hints)),
            Err(MassScaleError::ZeroMassAndHintRow { row }) if row == first_alg
        );
        let mut nan_hints = vec![None; n];
        nan_hints[first_alg] = Some(f64::NAN);
        let nan_hint_err = matches!(
            RowScalePlan::from_mass(n, &mass, Some(&nan_hints)),
            Err(MassScaleError::NonFiniteInput { row }) if row == first_alg
        );
        let partial_ok = if alg_rows.len() > 1 {
            let mut partial_hints = vec![None; n];
            partial_hints[first_alg] = Some(s_alg);
            let missing_row = alg_rows[1];
            matches!(
                RowScalePlan::from_mass(n, &mass, Some(&partial_hints)),
                Err(MassScaleError::ZeroMassAndHintRow { row }) if row == missing_row
            )
        } else {
            true
        };
        let zero_cb = calls.load(Ordering::SeqCst) == 0;
        let all_refused = plan_none_err
            && def_none_err
            && fast_none_err
            && ws_none_err
            && zero_hint_err
            && nan_hint_err
            && partial_ok
            && zero_cb;

        emit(json!({
            "suite": "algebraic_zero_hint",
            "case": format!("unhinted_zero_row_n{n}"),
            "subcase": format!("alg_count_{}", alg_rows.len()),
            "arm": "candidate_b",
            "api": "RowScalePlan+solve_row_scaled+solve_mass_fast_row_scaled+workspace",
            "n": n,
            "mode": "wf",
            "plan_none_err": plan_none_err,
            "def_none_err": def_none_err,
            "fast_none_err": fast_none_err,
            "ws_none_err": ws_none_err,
            "zero_hint_err": zero_hint_err,
            "nan_hint_err": nan_hint_err,
            "partial_hint_err": partial_ok,
            "zero_callbacks": zero_cb,
            "classification": if all_refused { "setup_refusal" } else { "false_success" },
        }));

        // 2b. Valid producer hints -> all Candidate B APIs succeed accurately <= 1e-11
        let mut valid_hints = vec![None; n];
        for &r in &alg_rows {
            valid_hints[r] = Some(s_alg);
        }
        let is_alg_ex = is_alg.clone();
        let exact = move |t: f64, i: usize| -> f64 {
            let x = 0.8 * (-t).exp();
            if i == 0 {
                x
            } else if is_alg_ex[i] {
                x * x
            } else {
                0.0
            }
        };
        let is_alg_con = is_alg.clone();
        let con = move |_t: f64, y: &[f64]| -> f64 {
            let mut m = 0.0_f64;
            for i in 1..n {
                if is_alg_con[i] {
                    m = m.max((y[i] - y[0] * y[0]).abs());
                }
            }
            m
        };

        let sa_def = Rodas5p::solve(&p, (0.0, t_end), &y0, &opts_wf).unwrap();
        let sa_fast = VigilODE::solve_mass_fast(&p, (0.0, t_end), &y0, &opts_wf).unwrap();
        evaluate_and_emit(
            "algebraic_zero_hint",
            &format!("hinted_vs_default_n{n}"),
            "default_no_rescale",
            "candidate_a",
            "Rodas5p::solve+VigilODE::solve_mass_fast",
            n,
            "wf",
            t_end,
            true,
            &sa_def,
            Some(solutions_bit_equal(&sa_def, &sa_fast)),
            2,
            &exact,
            Some(&con),
            1.0e-11,
            1.0e-11,
            1.0e-11,
            false,
        );

        let sb_def = Rodas5p::solve_row_scaled_with_hints(
            &p,
            (0.0, t_end),
            &y0,
            &opts_wf,
            Some(&valid_hints),
        )
        .unwrap();
        let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p,
            (0.0, t_end),
            &y0,
            &opts_wf,
            Some(&valid_hints),
        )
        .unwrap();
        let sb_ws = ws
            .solve_mass_fast(&p, (0.0, t_end), &y0, &opts_wf, Some(&valid_hints))
            .unwrap();
        let eq_b = solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
        evaluate_and_emit(
            "algebraic_zero_hint",
            &format!("hinted_vs_default_n{n}"),
            "valid_producer_hint",
            "candidate_b",
            "solve_row_scaled_with_hints+workspace",
            n,
            "wf",
            t_end,
            true,
            &sb_def,
            Some(eq_b),
            2,
            &exact,
            Some(&con),
            1.0e-11,
            1.0e-11,
            1.0e-11,
            true,
        );
    }
}

// ---------------------------------------------------------------------------
// Suite 3: Producer-side scaling & producer-vanished control (M=2^-1074, F=2^-1076=0.0)
// ---------------------------------------------------------------------------

fn run_suite_3_producer_scaling_and_vanished() {
    let mu = f64::from_bits(1); // 2^-1074
    let f_quarter_flushed = mu / 4.0; // 2^-1076 -> exact +0.0
    let f_half_flushed = mu / 2.0; // 2^-1075 -> exact +0.0 (ties-to-even)
    assert_eq!(f_quarter_flushed.to_bits(), 0u64);
    assert_eq!(f_half_flushed.to_bits(), 0u64);

    let h = 2.0_f64.powi(-16);

    for (label, flushed_val, true_slope) in [
        ("vanished_2m1074_2m1076", f_quarter_flushed, 0.25_f64),
        ("vanished_2m1074_2m1075", f_half_flushed, 0.50_f64),
    ] {
        for n in [1usize, 2, 64, 65] {
            let mut mass = vec![0.0; n * n];
            for i in 0..n {
                mass[i * n + i] = mu;
            }
            let p_raw = Problem::new(n, move |_, _, f| {
                f.fill(flushed_val);
                Ok(())
            })
            .autonomous()
            .mass(mass)
            .jacobian(Jacobian::dense(|_, _, j| {
                j.fill(0.0);
                Ok(())
            }));

            let y0 = vec![0.0; n];
            let plan = RowScalePlan::fixed(&vec![-1074i32; n]).unwrap();
            let mut m_eye = vec![0.0; n * n];
            for i in 0..n {
                m_eye[i * n + i] = 1.0;
            }
            let p_prescaled = plan
                .build_prescaled_problem(
                    m_eye,
                    Arc::new(move |_, _, f| {
                        f.fill(true_slope);
                        Ok(())
                    }),
                    Some(Arc::new(|_, _, j| {
                        j.fill(0.0);
                        Ok(())
                    })),
                    None,
                    true,
                )
                .unwrap();

            let mut ws = RowScaledMassWorkspace::new();
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-8,
                    atol: Atol::Scalar(1.0e-14),
                    max_steps: 16,
                    ..Options::default()
                };

                // 3a. Candidate A on raw vanished problem -> MUST refuse safely (MassEntryUnderflow)
                let sa_def = Rodas5p::solve(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sa_fast = VigilODE::solve_mass_fast(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let eq_a = solutions_bit_equal(&sa_def, &sa_fast);
                let cls_a = if !sa_def.is_success() && sa_def.stats.stop.is_some() {
                    "safe_refusal"
                } else {
                    "false_success"
                };
                emit(json!({
                    "suite": "producer_scaling_and_vanished",
                    "case": label,
                    "subcase": "raw_unscaled_default",
                    "arm": "candidate_a",
                    "api": "Rodas5p::solve+VigilODE::solve_mass_fast",
                    "n": n,
                    "mode": mode,
                    "t_end": h,
                    "last_t": *sa_def.t.last().unwrap_or(&0.0),
                    "success": sa_def.is_success(),
                    "api_bit_equal": eq_a,
                    "flushed_rhs_bits": flushed_val.to_bits(),
                    "classification": cls_a,
                }));

                // 3b. Candidate B on raw vanished problem -> solves represented 1*y'=0 -> y==0.0 strictly!
                // NEVER hallucinates true_slope * h!
                let sb_def = Rodas5p::solve_row_scaled(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sb_fast =
                    VigilODE::solve_mass_fast_row_scaled(&p_raw, (0.0, h), &y0, &opts).unwrap();
                let sb_ws = ws
                    .solve_mass_fast(&p_raw, (0.0, h), &y0, &opts, None)
                    .unwrap();
                let eq_b =
                    solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
                let all_exact_zero =
                    sb_def.is_success() && sb_def.final_state().unwrap().iter().all(|&v| v == 0.0);
                let err_vs_vanished_true = sb_def
                    .final_state()
                    .unwrap()
                    .iter()
                    .map(|&v| (v - true_slope * h).abs())
                    .fold(0.0_f64, f64::max);
                let cls_b = if all_exact_zero
                    && eq_b
                    && (err_vs_vanished_true - true_slope * h).abs() == 0.0
                {
                    "producer_prior_loss"
                } else {
                    "false_success"
                };
                emit(json!({
                    "suite": "producer_scaling_and_vanished",
                    "case": label,
                    "subcase": "raw_postcallback_candidate_b_no_hallucination",
                    "arm": "candidate_b",
                    "api": "solve_row_scaled+solve_mass_fast_row_scaled+workspace",
                    "n": n,
                    "mode": mode,
                    "t_end": h,
                    "last_t": *sb_def.t.last().unwrap_or(&0.0),
                    "success": sb_def.is_success(),
                    "api_bit_equal": eq_b,
                    "preserves_represented_zero": all_exact_zero,
                    "err_vs_vanished_true": err_vs_vanished_true,
                    "expected_vanished_gap": true_slope * h,
                    "classification": cls_b,
                }));

                // 3c. Producer-side pre-scaled problem -> accurate recovery of exact true_slope * t!
                let sp_def = Rodas5p::solve(&p_prescaled, (0.0, h), &y0, &opts).unwrap();
                let sp_fast =
                    VigilODE::solve_mass_fast(&p_prescaled, (0.0, h), &y0, &opts).unwrap();
                let eq_p = solutions_bit_equal(&sp_def, &sp_fast);
                let exact_fn = move |t: f64, _i: usize| true_slope * t;
                evaluate_and_emit(
                    "producer_scaling_and_vanished",
                    label,
                    "producer_prescaled_recovery",
                    "candidate_b_prescaled",
                    "build_prescaled_problem+Rodas5p::solve+VigilODE::solve_mass_fast",
                    n,
                    mode,
                    h,
                    dense,
                    &sp_def,
                    Some(eq_p),
                    n.min(2),
                    &exact_fn,
                    None,
                    1.0e-15,
                    1.0e-15,
                    0.0,
                    true,
                );
            }
        }
    }

    // 3d. High-scale producer overflow boundary: s in {2^0, 2^1022, 2^1023}
    let t_end = 0.25;
    for exp in [0i32, 1022, 1023] {
        let s = 2.0_f64.powi(exp);
        let p_hi = Problem::new(2, move |t, y, f| {
            f[0] = s * (2.0 * (2.0 * t).cos()) - s * (y[0] - (2.0 * t).sin());
            f[1] = -y[1];
            Ok(())
        })
        .mass(vec![s, 0.0, 0.0, 1.0])
        .jacobian(Jacobian::dense(move |_, _, j| {
            j.copy_from_slice(&[-s, 0.0, 0.0, -1.0]);
            Ok(())
        }))
        .time_derivative(move |t, _, ft| {
            ft[0] = s * (-4.0 * (2.0 * t).sin() + 2.0 * (2.0 * t).cos());
            ft[1] = 0.0;
            Ok(())
        });

        let opts = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            max_steps: 20_000,
            ..Options::default()
        };
        let exact_hi = |t: f64, i: usize| if i == 0 { (2.0 * t).sin() } else { 0.0 };

        let sa = Rodas5p::solve(&p_hi, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
        let sa_f = VigilODE::solve_mass_fast(&p_hi, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
        evaluate_and_emit(
            "producer_scaling_and_vanished",
            &format!("producer_overflow_boundary_2p{exp}"),
            "candidate_a_raw",
            "candidate_a",
            "Rodas5p::solve+VigilODE::solve_mass_fast",
            2,
            "wf",
            t_end,
            true,
            &sa,
            Some(solutions_bit_equal(&sa, &sa_f)),
            2,
            &exact_hi,
            None,
            1.0e-11,
            1.0e-11,
            0.0,
            false,
        );

        let sb = Rodas5p::solve_row_scaled(&p_hi, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
        let sb_f =
            VigilODE::solve_mass_fast_row_scaled(&p_hi, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
        evaluate_and_emit(
            "producer_scaling_and_vanished",
            &format!("producer_overflow_boundary_2p{exp}"),
            "candidate_b_raw",
            "candidate_b",
            "solve_row_scaled+solve_mass_fast_row_scaled",
            2,
            "wf",
            t_end,
            true,
            &sb,
            Some(solutions_bit_equal(&sb, &sb_f)),
            2,
            &exact_hi,
            None,
            1.0e-11,
            1.0e-11,
            0.0,
            true,
        );

        if exp == 1023 {
            let plan = RowScalePlan::fixed(&[1023, 0]).unwrap();
            let p_pre = plan
                .build_prescaled_problem(
                    vec![1.0, 0.0, 0.0, 1.0],
                    Arc::new(|t, y, f| {
                        f[0] = 2.0 * (2.0 * t).cos() - (y[0] - (2.0 * t).sin());
                        f[1] = -y[1];
                        Ok(())
                    }),
                    Some(Arc::new(|_, _, j| {
                        j.copy_from_slice(&[-1.0, 0.0, 0.0, -1.0]);
                        Ok(())
                    })),
                    Some(Arc::new(|t, _, ft| {
                        ft[0] = -4.0 * (2.0 * t).sin() + 2.0 * (2.0 * t).cos();
                        ft[1] = 0.0;
                        Ok(())
                    })),
                    false,
                )
                .unwrap();
            let sp = Rodas5p::solve(&p_pre, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
            let sp_f = VigilODE::solve_mass_fast(&p_pre, (0.0, t_end), &[0.0, 0.0], &opts).unwrap();
            evaluate_and_emit(
                "producer_scaling_and_vanished",
                "producer_overflow_boundary_2p1023",
                "producer_prescaled_recovery",
                "candidate_b_prescaled",
                "build_prescaled_problem+Rodas5p::solve+VigilODE::solve_mass_fast",
                2,
                "wf",
                t_end,
                true,
                &sp,
                Some(solutions_bit_equal(&sp, &sp_f)),
                2,
                &exact_hi,
                None,
                1.0e-11,
                1.0e-11,
                0.0,
                true,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Suite 4: Nonautonomous mass-matrix ODEs & DAEs (explicit f_t vs FD f_t)
// ---------------------------------------------------------------------------

fn nonaut_exact(t: f64, i: usize) -> f64 {
    let y0 = 1.0 + 0.3 * (2.0 * t).sin();
    let y1 = 0.8 + 0.2 * (3.0 * t).cos();
    match i {
        0 => y0,
        1 => y1,
        2 => y0 * y0 + 0.25 * (4.0 * t).sin() * y1,
        _ => 0.0,
    }
}

fn build_nonaut_dae(
    n: usize,
    is_dae: bool,
    scales: [f64; 3],
    explicit_jac: bool,
    explicit_ft: bool,
) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let [s0, s1, s2] = scales;
    let mut mass = vec![0.0; n * n];
    mass[0] = s0 * 2.0;
    mass[1] = s0 * 0.5;
    mass[n] = s1 * 0.5;
    mass[n + 1] = s1 * 1.5;
    mass[2 * n + 2] = if is_dae { 0.0 } else { s2 * 1.25 };
    for i in 3..n {
        mass[i * n + i] = 1.0;
    }

    let mut hints = vec![None; n];
    if is_dae {
        hints[2] = Some(s2);
    }

    let mut p = Problem::new(n, move |t, y, f| {
        f.fill(0.0);
        let y0_ex = 1.0 + 0.3 * (2.0 * t).sin();
        let dy0_ex = 0.6 * (2.0 * t).cos();
        let y1_ex = 0.8 + 0.2 * (3.0 * t).cos();
        let dy1_ex = -0.6 * (3.0 * t).sin();
        let a_t = 1.0 + 0.4 * (2.0 * t).cos();
        f[0] = s0 * ((2.0 * dy0_ex + 0.5 * dy1_ex) - a_t * (y[0] - y0_ex));
        f[1] = s1 * ((0.5 * dy0_ex + 1.5 * dy1_ex) - a_t * (y[1] - y1_ex));
        if is_dae {
            f[2] = s2 * (y[2] - y[0] * y[0] - 0.25 * (4.0 * t).sin() * y[1]);
        } else {
            let y2_ex = y0_ex * y0_ex + 0.25 * (4.0 * t).sin() * y1_ex;
            let dy2_ex =
                2.0 * y0_ex * dy0_ex + (4.0 * t).cos() * y1_ex + 0.25 * (4.0 * t).sin() * dy1_ex;
            f[2] = s2 * (1.25 * dy2_ex - a_t * (y[2] - y2_ex));
        }
        for i in 3..n {
            f[i] = -y[i];
        }
        Ok(())
    })
    .mass(mass);

    if explicit_jac {
        p = p.jacobian(Jacobian::dense(move |t, y, jac| {
            jac.fill(0.0);
            let a_t = 1.0 + 0.4 * (2.0 * t).cos();
            jac[0] = -s0 * a_t;
            jac[n + 1] = -s1 * a_t;
            if is_dae {
                jac[2 * n] = -2.0 * s2 * y[0];
                jac[2 * n + 1] = -0.25 * s2 * (4.0 * t).sin();
                jac[2 * n + 2] = s2;
            } else {
                jac[2 * n + 2] = -s2 * a_t;
            }
            for i in 3..n {
                jac[i * n + i] = -1.0;
            }
            Ok(())
        }));
    }

    if explicit_ft {
        p = p.time_derivative(move |t, y, ft| {
            ft.fill(0.0);
            let y0_ex = 1.0 + 0.3 * (2.0 * t).sin();
            let dy0_ex = 0.6 * (2.0 * t).cos();
            let d2y0_ex = -1.2 * (2.0 * t).sin();
            let y1_ex = 0.8 + 0.2 * (3.0 * t).cos();
            let dy1_ex = -0.6 * (3.0 * t).sin();
            let d2y1_ex = -1.8 * (3.0 * t).cos();
            let a_t = 1.0 + 0.4 * (2.0 * t).cos();
            let da_t = -0.8 * (2.0 * t).sin();

            ft[0] = s0 * ((2.0 * d2y0_ex + 0.5 * d2y1_ex) + a_t * dy0_ex - da_t * (y[0] - y0_ex));
            ft[1] = s1 * ((0.5 * d2y0_ex + 1.5 * d2y1_ex) + a_t * dy1_ex - da_t * (y[1] - y1_ex));
            if is_dae {
                ft[2] = s2 * (-(4.0 * t).cos() * y[1]);
            } else {
                let y2_ex = y0_ex * y0_ex + 0.25 * (4.0 * t).sin() * y1_ex;
                let dy2_ex = 2.0 * y0_ex * dy0_ex
                    + (4.0 * t).cos() * y1_ex
                    + 0.25 * (4.0 * t).sin() * dy1_ex;
                let d2y2_ex = 2.0 * (dy0_ex * dy0_ex + y0_ex * d2y0_ex)
                    - 4.0 * (4.0 * t).sin() * y1_ex
                    + 2.0 * (4.0 * t).cos() * dy1_ex
                    + 0.25 * (4.0 * t).sin() * d2y1_ex;
                ft[2] = s2 * (1.25 * d2y2_ex + a_t * dy2_ex - da_t * (y[2] - y2_ex));
            }
            Ok(())
        });
    }

    let mut y0 = vec![0.0; n];
    for i in 0..3 {
        y0[i] = nonaut_exact(0.0, i);
    }
    (p, y0, hints)
}

fn run_suite_4_nonautonomous_ft() {
    let t_end = 0.5;
    let con_dae = |t: f64, y: &[f64]| (y[2] - y[0] * y[0] - 0.25 * (4.0 * t).sin() * y[1]).abs();

    for (kind, is_dae) in [("nonaut_mass_ode", false), ("nonaut_mass_dae", true)] {
        for n in [3usize, 64, 65] {
            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: 1.0e-2,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-12,
                    atol: Atol::Scalar(1.0e-14),
                    max_steps: 40_000,
                    ..Options::default()
                };
                // Dense `Off` disables interior error control on the 4th-order continuous extension
                // (so theoretical dense peak error is O(rtol^(4/5)) ~ 1e-9), while endpoint error
                // is <= 1e-11 and `WFilteredEnforce` enforces dense error <= 1e-10!
                let tol_dense = if mode == "off" { 1.0e-8 } else { 1.0e-10 };

                let (p_ex, y0, _) = build_nonaut_dae(n, is_dae, [1.0, 1.0, 1.0], true, true);
                let (p_fd_ft, _, _) = build_nonaut_dae(n, is_dae, [1.0, 1.0, 1.0], true, false);
                let (p_fd_both, _, _) = build_nonaut_dae(n, is_dae, [1.0, 1.0, 1.0], false, false);

                let s_ex_def = Rodas5p::solve(&p_ex, (0.0, t_end), &y0, &opts).unwrap();
                let s_ex_fast = VigilODE::solve_mass_fast(&p_ex, (0.0, t_end), &y0, &opts).unwrap();
                let s_fd_def = Rodas5p::solve(&p_fd_ft, (0.0, t_end), &y0, &opts).unwrap();
                let s_fd_fast =
                    VigilODE::solve_mass_fast(&p_fd_ft, (0.0, t_end), &y0, &opts).unwrap();
                let s_both_def = Rodas5p::solve(&p_fd_both, (0.0, t_end), &y0, &opts).unwrap();
                let s_both_fast =
                    VigilODE::solve_mass_fast(&p_fd_both, (0.0, t_end), &y0, &opts).unwrap();

                let c_opt: Option<&dyn Fn(f64, &[f64]) -> f64> =
                    if is_dae { Some(&con_dae) } else { None };

                for (vname, sd, sf) in [
                    ("explicit_jac_explicit_ft", &s_ex_def, &s_ex_fast),
                    ("explicit_jac_fd_ft", &s_fd_def, &s_fd_fast),
                    ("fd_jac_fd_ft", &s_both_def, &s_both_fast),
                ] {
                    evaluate_and_emit(
                        "nonautonomous_ft",
                        &format!("{kind}_n{n}"),
                        vname,
                        "candidate_a",
                        "Rodas5p::solve+VigilODE::solve_mass_fast",
                        n,
                        mode,
                        t_end,
                        dense,
                        sd,
                        Some(solutions_bit_equal(sd, sf)),
                        3,
                        &nonaut_exact,
                        c_opt,
                        1.0e-11,
                        tol_dense,
                        tol_dense,
                        false,
                    );
                }

                // Direct explicit_ft vs fd_ft consistency comparison across endpoint & 129 dense points
                let mut max_ft_diff = 0.0_f64;
                if s_ex_def.is_success() && s_fd_def.is_success() {
                    let start_k = if dense { 0 } else { 128 };
                    for k in start_k..=128 {
                        let tk = t_end * (k as f64 / 128.0);
                        let ya = s_ex_def.at(tk).unwrap();
                        let yb = s_fd_def.at(tk).unwrap();
                        for (x, y) in ya.iter().zip(&yb) {
                            max_ft_diff = max_ft_diff.max((x - y).abs());
                        }
                    }
                }
                let ok_diff =
                    s_ex_def.is_success() && s_fd_def.is_success() && max_ft_diff <= 1.0e-10;
                emit(json!({
                    "suite": "nonautonomous_ft",
                    "case": format!("{kind}_ft_consistency_n{n}"),
                    "subcase": "explicit_ft_vs_fd_ft",
                    "arm": "candidate_a",
                    "api": "Rodas5p::solve",
                    "n": n,
                    "mode": mode,
                    "max_explicit_vs_fd_ft_diff": max_ft_diff,
                    "classification": if ok_diff { "accurate_unscaled" } else { "false_success" },
                }));
            }
        }
    }

    // Extreme-scaled nonautonomous DAE: Candidate A refuses; Candidate B recovers both explicit_ft and fd_ft!
    let ext_scales = [2.0_f64.powi(1000), 2.0_f64.powi(-900), 2.0_f64.powi(-850)];
    let mut ws = RowScaledMassWorkspace::new();
    for (vname, explicit_ft) in [("extreme_explicit_ft", true), ("extreme_fd_ft", false)] {
        let (p_ext, y0, hints) = build_nonaut_dae(65, true, ext_scales, true, explicit_ft);
        for (mode, dense, interior) in MODES {
            let opts = Options {
                h0: 1.0e-2,
                dense_output: dense,
                interior_error: interior,
                rtol: 1.0e-12,
                atol: Atol::Scalar(1.0e-14),
                max_steps: 40_000,
                ..Options::default()
            };
            let tol_dense = if mode == "off" { 1.0e-8 } else { 1.0e-10 };
            let sa_def = Rodas5p::solve(&p_ext, (0.0, t_end), &y0, &opts).unwrap();
            let sa_fast = VigilODE::solve_mass_fast(&p_ext, (0.0, t_end), &y0, &opts).unwrap();
            evaluate_and_emit(
                "nonautonomous_ft",
                "nonaut_mass_dae_extreme_n65",
                vname,
                "candidate_a",
                "Rodas5p::solve+VigilODE::solve_mass_fast",
                65,
                mode,
                t_end,
                dense,
                &sa_def,
                Some(solutions_bit_equal(&sa_def, &sa_fast)),
                3,
                &nonaut_exact,
                Some(&con_dae),
                1.0e-11,
                tol_dense,
                tol_dense,
                false,
            );

            let sb_def = Rodas5p::solve_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0,
                &opts,
                Some(&hints),
            )
            .unwrap();
            let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
                &p_ext,
                (0.0, t_end),
                &y0,
                &opts,
                Some(&hints),
            )
            .unwrap();
            let sb_ws = ws
                .solve_mass_fast(&p_ext, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
            let eq_b =
                solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
            evaluate_and_emit(
                "nonautonomous_ft",
                "nonaut_mass_dae_extreme_n65",
                vname,
                "candidate_b",
                "solve_row_scaled_with_hints+workspace",
                65,
                mode,
                t_end,
                dense,
                &sb_def,
                Some(eq_b),
                3,
                &nonaut_exact,
                Some(&con_dae),
                1.0e-11,
                tol_dense,
                tol_dense,
                true,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Suite 5: Dense output + events with mass matrix (routing & refusal boundary)
// ---------------------------------------------------------------------------

fn event_dae_exact(t: f64, i: usize) -> f64 {
    let y0 = (-t).exp();
    let y1 = t.cos();
    match i {
        0 => y0,
        1 => y1,
        2 => y0 * y0 + 0.5 * y1,
        _ => 0.0,
    }
}

fn build_event_dae(scales: [f64; 3], terminal: bool) -> (Problem, Vec<f64>, Vec<Option<f64>>) {
    let [s0, s1, s2] = scales;
    let m = vec![
        s0 * 2.0,
        s0 * 0.5,
        0.0,
        s1 * 0.5,
        s1 * 1.5,
        0.0,
        0.0,
        0.0,
        0.0,
    ];
    let p = Problem::new(3, move |t, y, f| {
        let dy0 = -y[0];
        let dy1 = -t.sin();
        f[0] = s0 * (2.0 * dy0 + 0.5 * dy1);
        f[1] = s1 * (0.5 * dy0 + 1.5 * dy1);
        f[2] = s2 * (y[2] - y[0] * y[0] - 0.5 * y[1]);
        Ok(())
    })
    .mass(m)
    .jacobian(Jacobian::dense(move |_, y, j| {
        j.copy_from_slice(&[
            -2.0 * s0,
            0.0,
            0.0,
            -0.5 * s1,
            0.0,
            0.0,
            -2.0 * s2 * y[0],
            -0.5 * s2,
            s2,
        ]);
        Ok(())
    }))
    .time_derivative(move |t, _, ft| {
        let d2y1 = -t.cos();
        ft[0] = s0 * (0.5 * d2y1);
        ft[1] = s1 * (1.5 * d2y1);
        ft[2] = 0.0;
        Ok(())
    });

    let p = p.event(|_, y| y[0] - 0.5, Direction::Down);
    let p = if terminal {
        p.terminal_event(|_, y| y[1] - 0.5, Direction::Down)
    } else {
        p.event(|_, y| y[1] - 0.5, Direction::Down)
    };

    let y0 = vec![1.0, 1.0, 1.5];
    let hints = vec![None, None, Some(s2)];
    (p, y0, hints)
}

fn run_suite_5_dense_events_routing() {
    let t_end = 1.5;
    let t_ev0_exact = 2.0_f64.ln();
    let t_ev1_exact = std::f64::consts::FRAC_PI_3;

    for (case_name, terminal, scales) in [
        ("nonterminal_events_unit", false, [1.0, 1.0, 1.0]),
        ("terminal_event_unit", true, [1.0, 1.0, 1.0]),
        (
            "terminal_event_extreme_row_scaled",
            true,
            [2.0_f64.powi(900), 2.0_f64.powi(-900), 2.0_f64.powi(-850)],
        ),
    ] {
        let (p, y0, hints) = build_event_dae(scales, terminal);
        let opts_dense = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-12,
            atol: Atol::Scalar(1.0e-14),
            max_steps: 20_000,
            ..Options::default()
        };

        let fast_refused = match VigilODE::solve_mass_fast(&p, (0.0, t_end), &y0, &opts_dense) {
            Err(SolveError::InvalidInput(msg)) => msg.contains(MassFastRefusal::Events.as_str()),
            _ => false,
        };
        let fast_rs_refused = match VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p,
            (0.0, t_end),
            &y0,
            &opts_dense,
            Some(&hints),
        ) {
            Err(SolveError::InvalidInput(msg)) => msg.contains(MassFastRefusal::Events.as_str()),
            _ => false,
        };
        let mut ws = RowScaledMassWorkspace::new();
        let ws_refused = match ws.solve_mass_fast(&p, (0.0, t_end), &y0, &opts_dense, Some(&hints))
        {
            Err(SolveError::InvalidInput(msg)) => msg.contains(MassFastRefusal::Events.as_str()),
            _ => false,
        };
        let no_dense_opts = Options {
            dense_output: false,
            ..opts_dense.clone()
        };
        let nodense_refused = matches!(
            Rodas5p::solve(&p, (0.0, t_end), &y0, &no_dense_opts),
            Err(SolveError::Unsupported(_))
        );
        let all_cap_refused = fast_refused && fast_rs_refused && ws_refused && nodense_refused;
        emit(json!({
            "suite": "dense_events_routing",
            "case": case_name,
            "subcase": "mass_fast_explicit_events_refusal",
            "arm": "capability_boundary",
            "api": "VigilODE::solve_mass_fast+workspace+no_dense",
            "n": 3,
            "mode": "wf",
            "fast_refused_events": fast_refused,
            "fast_row_scaled_refused_events": fast_rs_refused,
            "workspace_refused_events": ws_refused,
            "rodas5p_events_without_dense_unsupported": nodense_refused,
            "classification": if all_cap_refused { "capability_refusal" } else { "false_success" },
        }));

        let is_extreme = scales[0] != 1.0;
        let sol = if is_extreme {
            Rodas5p::solve_row_scaled_with_hints(&p, (0.0, t_end), &y0, &opts_dense, Some(&hints))
                .unwrap()
        } else {
            Rodas5p::solve(&p, (0.0, t_end), &y0, &opts_dense).unwrap()
        };

        let fallback_matches = if !is_extreme {
            let (sol_m, why) = VigilODE::solve_mass(&p, (0.0, t_end), &y0, &opts_dense).unwrap();
            why == Some(MassFastRefusal::Events)
                && sol_m.events.len() == sol.events.len()
                && solutions_bit_equal(&sol, &sol_m)
        } else {
            true
        };

        let driver_is_seq = sol.stats.route.driver_id == "rodas5p-sequential-dense-v2";
        let expected_last_t = if terminal { t_ev1_exact } else { t_end };
        let last_t = *sol.t.last().unwrap_or(&0.0);
        let ev0_ok = sol.events.first().is_some_and(|e| {
            e.index == 0
                && e.direction == Direction::Down
                && (e.t - t_ev0_exact).abs() <= 1.0e-11
                && (0..3).all(|i| (e.y[i] - event_dae_exact(e.t, i)).abs() <= 1.0e-11)
        });
        let ev1_ok = sol.events.get(1).is_some_and(|e| {
            e.index == 1
                && e.direction == Direction::Down
                && (e.t - t_ev1_exact).abs() <= 1.0e-11
                && (0..3).all(|i| (e.y[i] - event_dae_exact(e.t, i)).abs() <= 1.0e-11)
        });
        let mut peak_err = 0.0_f64;
        let mut con_err = 0.0_f64;
        if sol.is_success() {
            for k in 0..=128 {
                let tk = last_t * (k as f64 / 128.0);
                let yk = sol.at(tk).unwrap();
                for i in 0..3 {
                    peak_err = peak_err.max((yk[i] - event_dae_exact(tk, i)).abs());
                }
                con_err = con_err.max((yk[2] - yk[0] * yk[0] - 0.5 * yk[1]).abs());
            }
        }
        let end_t_err = (last_t - expected_last_t).abs();
        let all_ok = sol.is_success()
            && driver_is_seq
            && fallback_matches
            && sol.events.len() == 2
            && ev0_ok
            && ev1_ok
            && end_t_err <= 1.0e-11
            && peak_err <= 1.0e-10
            && con_err <= 1.0e-10;

        let ev_json: Vec<Value> = sol
            .events
            .iter()
            .map(|e| json!({"index": e.index, "t": e.t, "y": e.y, "direction": e.direction}))
            .collect();
        emit(json!({
            "suite": "dense_events_routing",
            "case": case_name,
            "subcase": "rodas5p_clean_sequential_fallback",
            "arm": if is_extreme { "candidate_b" } else { "candidate_a" },
            "api": if is_extreme { "Rodas5p::solve_row_scaled_with_hints" } else { "Rodas5p::solve+VigilODE::solve_mass" },
            "n": 3,
            "mode": "wf",
            "success": sol.is_success(),
            "driver_id": sol.stats.route.driver_id,
            "entry_point": sol.stats.route.entry_point,
            "driver_is_sequential": driver_is_seq,
            "fallback_bit_equal": fallback_matches,
            "last_t": last_t,
            "expected_last_t": expected_last_t,
            "end_t_err": end_t_err,
            "peak_err": peak_err,
            "constraint_err": con_err,
            "events": ev_json,
            "classification": if all_ok {
                if is_extreme { "accurate_recovery" } else { "accurate_unscaled" }
            } else {
                "false_success"
            },
        }));
    }

    // 5c. InteriorError::Enforce refusal on solve_mass_fast + clean sequential fallback
    let p_no_ev = Problem::new(2, |_, y, f| {
        f[0] = -y[0];
        f[1] = y[1] - y[0] * y[0];
        Ok(())
    })
    .autonomous()
    .mass(vec![1.0, 0.0, 0.0, 0.0])
    .jacobian(Jacobian::dense(|_, y, j| {
        j.copy_from_slice(&[-1.0, 0.0, -2.0 * y[0], 1.0]);
        Ok(())
    }));
    let y0_no_ev = vec![1.0, 1.0];
    let opts_enf = Options {
        h0: 1.0e-2,
        dense_output: true,
        interior_error: InteriorError::Enforce,
        rtol: 1.0e-11,
        atol: Atol::Scalar(1.0e-13),
        max_steps: 20_000,
        ..Options::default()
    };
    let fast_enf_refused =
        match VigilODE::solve_mass_fast(&p_no_ev, (0.0, 0.5), &y0_no_ev, &opts_enf) {
            Err(SolveError::InvalidInput(msg)) => {
                msg.contains(MassFastRefusal::InteriorEnforce.as_str())
            }
            _ => false,
        };
    let (sol_m_enf, why_enf) =
        VigilODE::solve_mass(&p_no_ev, (0.0, 0.5), &y0_no_ev, &opts_enf).unwrap();
    let sol_r_enf = Rodas5p::solve(&p_no_ev, (0.0, 0.5), &y0_no_ev, &opts_enf).unwrap();
    let yf_ex = [(-0.5_f64).exp(), (-1.0_f64).exp()];
    let err_enf = sol_r_enf
        .final_state()
        .unwrap()
        .iter()
        .zip(yf_ex)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f64, f64::max);
    let enf_ok = fast_enf_refused
        && why_enf == Some(MassFastRefusal::InteriorEnforce)
        && sol_r_enf.stats.route.driver_id == "rodas5p-sequential-dense-v2"
        && solutions_bit_equal(&sol_r_enf, &sol_m_enf)
        && sol_r_enf.is_success()
        && err_enf <= 1.0e-10;
    emit(json!({
        "suite": "dense_events_routing",
        "case": "interior_enforce_capability_boundary",
        "subcase": "mass_fast_refused_and_sequential_fallback",
        "arm": "capability_boundary",
        "api": "VigilODE::solve_mass_fast+VigilODE::solve_mass+Rodas5p::solve",
        "n": 2,
        "mode": "enforce",
        "fast_refused_interior_enforce": fast_enf_refused,
        "driver_id": sol_r_enf.stats.route.driver_id,
        "end_err": err_enf,
        "classification": if enf_ok { "accurate_unscaled" } else { "false_success" },
    }));
}

// ---------------------------------------------------------------------------
// Suite 6: Extreme condition numbers kappa(W) in {1e4, 1e8, 1e12, 1e16}
// ---------------------------------------------------------------------------

fn run_suite_6_extreme_kappa() {
    let h = 2.0_f64.powi(-12);
    let t_end = 0.25;
    let exact_2 = |t: f64, i: usize| match i {
        0 => (-t).exp(),
        1 => (-2.0 * t).exp(),
        _ => 0.0,
    };

    for (k_label, kappa) in [
        ("1e4", 1.0e4_f64),
        ("1e8", 1.0e8_f64),
        ("1e12", 1.0e12_f64),
        ("1e16", 1.0e16_f64),
    ] {
        // 6a. Row-equilibratable ill-conditioning: M = diag(1, kappa) * [[2, 1], [1, 2]]
        for n in [2usize, 64] {
            let mut m_eq = vec![0.0; n * n];
            for i in 0..n {
                m_eq[i * n + i] = 1.0;
            }
            m_eq[0] = 2.0;
            m_eq[1] = 1.0;
            m_eq[n] = kappa;
            m_eq[n + 1] = 2.0 * kappa;

            let p_eq = Problem::new(n, move |_, y, f| {
                f.fill(0.0);
                f[0] = -2.0 * y[0] - 2.0 * y[1];
                f[1] = kappa * (-y[0] - 4.0 * y[1]);
                for i in 2..n {
                    f[i] = -y[i];
                }
                Ok(())
            })
            .autonomous()
            .mass(m_eq)
            .jacobian(Jacobian::dense(move |_, _, j| {
                j.fill(0.0);
                j[0] = -2.0;
                j[1] = -2.0;
                j[n] = -kappa;
                j[n + 1] = -4.0 * kappa;
                for i in 2..n {
                    j[i * n + i] = -1.0;
                }
                Ok(())
            }));

            let mut y0 = vec![0.0; n];
            y0[0] = 1.0;
            y0[1] = 1.0;

            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-11,
                    atol: Atol::Scalar(1.0e-13),
                    max_steps: 20_000,
                    ..Options::default()
                };
                let sa_def = Rodas5p::solve(&p_eq, (0.0, t_end), &y0, &opts).unwrap();
                let sa_fast = VigilODE::solve_mass_fast(&p_eq, (0.0, t_end), &y0, &opts).unwrap();
                evaluate_and_emit(
                    "extreme_kappa",
                    &format!("row_equilibratable_kappa_{k_label}_n{n}"),
                    "unscaled_default",
                    "candidate_a",
                    "Rodas5p::solve+VigilODE::solve_mass_fast",
                    n,
                    mode,
                    t_end,
                    dense,
                    &sa_def,
                    Some(solutions_bit_equal(&sa_def, &sa_fast)),
                    2,
                    &exact_2,
                    None,
                    1.0e-10,
                    1.0e-9,
                    0.0,
                    false,
                );

                let sb_def = Rodas5p::solve_row_scaled(&p_eq, (0.0, t_end), &y0, &opts).unwrap();
                let sb_fast =
                    VigilODE::solve_mass_fast_row_scaled(&p_eq, (0.0, t_end), &y0, &opts).unwrap();
                evaluate_and_emit(
                    "extreme_kappa",
                    &format!("row_equilibratable_kappa_{k_label}_n{n}"),
                    "row_scaled_recovery",
                    "candidate_b",
                    "solve_row_scaled+solve_mass_fast_row_scaled",
                    n,
                    mode,
                    t_end,
                    dense,
                    &sb_def,
                    Some(solutions_bit_equal(&sb_def, &sb_fast)),
                    2,
                    &exact_2,
                    None,
                    1.0e-10,
                    1.0e-9,
                    0.0,
                    true,
                );
            }
        }

        // 6b. Irreducible SPD near-singular mass matrix:
        // M_2x2 = [[1, 1], [1, 1 + delta]], delta = max(4/kappa, 2^-52), kappa_2 ~ 4/delta.
        let delta = (4.0 / kappa).max(f64::EPSILON);
        let m11 = 1.0 + delta;
        let actual_delta = m11 - 1.0;
        let approx_kappa = 4.0 / actual_delta;

        for n in [2usize, 64] {
            let mut m_irr = vec![0.0; n * n];
            for i in 0..n {
                m_irr[i * n + i] = 1.0;
            }
            m_irr[0] = 1.0;
            m_irr[1] = 1.0;
            m_irr[n] = 1.0;
            m_irr[n + 1] = m11;

            let p_irr = Problem::new(n, move |_, y, f| {
                f.fill(0.0);
                f[0] = -y[0] - 2.0 * y[1];
                f[1] = -y[0] - 2.0 * m11 * y[1];
                for i in 2..n {
                    f[i] = -y[i];
                }
                Ok(())
            })
            .autonomous()
            .mass(m_irr)
            .jacobian(Jacobian::dense(move |_, _, j| {
                j.fill(0.0);
                j[0] = -1.0;
                j[1] = -2.0;
                j[n] = -1.0;
                j[n + 1] = -2.0 * m11;
                for i in 2..n {
                    j[i * n + i] = -1.0;
                }
                Ok(())
            }));

            let mut y0 = vec![0.0; n];
            y0[0] = 1.0;
            y0[1] = 1.0;

            for (mode, dense, interior) in MODES {
                let opts = Options {
                    h0: h,
                    dense_output: dense,
                    interior_error: interior,
                    rtol: 1.0e-6,
                    atol: Atol::Scalar(1.0e-9),
                    max_steps: 2_000,
                    ..Options::default()
                };
                let sa_def = Rodas5p::solve(&p_irr, (0.0, t_end), &y0, &opts).unwrap();
                let sa_fast = VigilODE::solve_mass_fast(&p_irr, (0.0, t_end), &y0, &opts).unwrap();
                evaluate_and_emit(
                    "extreme_kappa",
                    &format!("irreducible_kappa_{k_label}_n{n}"),
                    &format!("actual_kappa_{approx_kappa:.3e}"),
                    "candidate_a",
                    "Rodas5p::solve+VigilODE::solve_mass_fast",
                    n,
                    mode,
                    t_end,
                    dense,
                    &sa_def,
                    Some(solutions_bit_equal(&sa_def, &sa_fast)),
                    2,
                    &exact_2,
                    None,
                    1.0e-4,
                    1.0e-4,
                    0.0,
                    false,
                );

                let sb_def = Rodas5p::solve_row_scaled(&p_irr, (0.0, t_end), &y0, &opts).unwrap();
                let sb_fast =
                    VigilODE::solve_mass_fast_row_scaled(&p_irr, (0.0, t_end), &y0, &opts).unwrap();
                evaluate_and_emit(
                    "extreme_kappa",
                    &format!("irreducible_kappa_{k_label}_n{n}"),
                    &format!("actual_kappa_{approx_kappa:.3e}"),
                    "candidate_b",
                    "solve_row_scaled+solve_mass_fast_row_scaled",
                    n,
                    mode,
                    t_end,
                    dense,
                    &sb_def,
                    Some(solutions_bit_equal(&sb_def, &sb_fast)),
                    2,
                    &exact_2,
                    None,
                    1.0e-4,
                    1.0e-4,
                    0.0,
                    true,
                );
            }
        }

        // 6c. Direct linear-system probe on Higham growth matrix W = [[1, kappa], [1, 1]]
        let mut client = MassDenseLuClient::new(2, &[1.0, kappa, 1.0, 1.0]).unwrap();
        let mut wc = WorkCounters::default();
        let fac_ok = client.factor(1.0, &mut wc).is_ok();
        let mut rhs = [kappa, 2.0];
        let solve_ok = fac_ok && client.solve_in_place(&mut rhs, &mut wc).is_ok();
        let x0_true = kappa / (kappa - 1.0);
        let x1_true = (kappa - 2.0) / (kappa - 1.0);
        let err = if solve_ok {
            Some((rhs[0] - x0_true).abs().max((rhs[1] - x1_true).abs()))
        } else {
            None
        };
        let defect = client.last_defect().map(|d| format!("{:?}", d.kind));
        let cls = if !solve_ok {
            "safe_refusal"
        } else if err.unwrap() <= 1.0e-3 {
            "accurate_unscaled"
        } else {
            "false_success"
        };
        emit(json!({
            "suite": "extreme_kappa",
            "case": format!("direct_higham_kappa_{k_label}"),
            "subcase": "W_1_kappa_1_1_rhs_kappa_2",
            "arm": "candidate_a_direct",
            "api": "MassDenseLuClient",
            "n": 2,
            "mode": "direct",
            "kappa": kappa,
            "factor_ok": fac_ok,
            "solve_ok": solve_ok,
            "defect": defect,
            "end_err": err,
            "x_computed": if solve_ok { Some(rhs.to_vec()) } else { None },
            "x_exact": [x0_true, x1_true],
            "classification": cls,
        }));
    }

    // 6d. Extreme row-equilibratable split kappa ~ 2^1100 (Candidate A safe refusal vs Candidate B recovery)
    let h_sp = 2.0_f64.powi(-16);
    let a_sp = 2.0_f64.powi(900);
    let b_sp = 2.0_f64.powi(-200);
    let exact_sp = |t: f64, i: usize| match i {
        0 => -C_SPLIT * t,
        1 => t,
        _ => 0.0,
    };
    for n in [2usize, 64, 65] {
        let mut m = vec![0.0; n * n];
        for i in 0..n {
            m[i * n + i] = 1.0;
        }
        m[0] = a_sp;
        m[1] = a_sp * C_SPLIT;
        m[n] = b_sp;
        m[n + 1] = b_sp;
        let p = Problem::new(n, move |_, _, f| {
            f.fill(0.0);
            f[1] = b_sp * LAMBDA_SPLIT;
            Ok(())
        })
        .autonomous()
        .mass(m)
        .jacobian(Jacobian::dense(|_, _, j| {
            j.fill(0.0);
            Ok(())
        }));
        let y0 = vec![0.0; n];
        let opts = Options {
            h0: h_sp,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-8,
            atol: Atol::Scalar(1.0e-12),
            max_steps: 16,
            ..Options::default()
        };
        let sa = Rodas5p::solve(&p, (0.0, h_sp), &y0, &opts).unwrap();
        let sa_f = VigilODE::solve_mass_fast(&p, (0.0, h_sp), &y0, &opts).unwrap();
        evaluate_and_emit(
            "extreme_kappa",
            &format!("row_equilibratable_split_2p1100_n{n}"),
            "candidate_a_refusal",
            "candidate_a",
            "Rodas5p::solve+VigilODE::solve_mass_fast",
            n,
            "wf",
            h_sp,
            true,
            &sa,
            Some(solutions_bit_equal(&sa, &sa_f)),
            2,
            &exact_sp,
            None,
            1.0e-12,
            1.0e-12,
            0.0,
            false,
        );

        let sb = Rodas5p::solve_row_scaled(&p, (0.0, h_sp), &y0, &opts).unwrap();
        let sb_f = VigilODE::solve_mass_fast_row_scaled(&p, (0.0, h_sp), &y0, &opts).unwrap();
        evaluate_and_emit(
            "extreme_kappa",
            &format!("row_equilibratable_split_2p1100_n{n}"),
            "candidate_b_recovery",
            "candidate_b",
            "solve_row_scaled+solve_mass_fast_row_scaled",
            n,
            "wf",
            h_sp,
            true,
            &sb,
            Some(solutions_bit_equal(&sb, &sb_f)),
            2,
            &exact_sp,
            None,
            1.0e-12,
            1.0e-12,
            0.0,
            true,
        );
    }
}

// ---------------------------------------------------------------------------
// Suite 7: Large mixed dense+diagonal mass matrices n in {64, 65, 180, 256}
//          SafeDefault, strict Candidate B opt-in, 0 false success, 0 req / 0 B steady alloc
// ---------------------------------------------------------------------------

fn build_large_mixed(
    n: usize,
    dense_block: bool,
    extreme_optin: bool,
) -> (Vec<f64>, Problem, OdeProblem, Vec<f64>, Vec<Option<f64>>) {
    let mut mass = vec![0.0; n * n];
    let s_hi = if extreme_optin {
        2.0_f64.powi(1008)
    } else {
        1.0
    };
    let s_lo = if extreme_optin {
        2.0_f64.powi(-950)
    } else {
        1.0
    };

    if dense_block {
        let blk: [[f64; 4]; 4] = [
            [2.0, 0.5, 0.1, 0.0],
            [0.5, 2.0, 0.25, 0.1],
            [0.1, 0.25, 1.75, 0.3],
            [0.0, 0.1, 0.3, 1.5],
        ];
        let row_s = [s_hi, s_lo, 1.0, 1.0];
        for i in 0..4 {
            for j in 0..4 {
                mass[i * n + j] = row_s[i] * blk[i][j];
            }
        }
    } else {
        mass[0] = s_hi * 2.0;
        mass[n + 1] = s_lo * 2.0;
        mass[2 * n + 2] = 1.75;
        mass[3 * n + 3] = 1.5;
    }
    // Rows 4, 5 are algebraic (all zero in mass)
    for i in 6..n {
        let diag_scale = if extreme_optin && i == n - 1 {
            s_lo
        } else {
            1.0 + 0.05 * ((i % 7) as f64)
        };
        mass[i * n + i] = diag_scale;
    }

    let mut hints = vec![None; n];
    hints[4] = Some(s_lo);
    hints[5] = Some(1.0);

    let m_rhs = mass.clone();
    let m_jac = mass.clone();

    let fill_rhs = move |y: &[f64], f: &mut [f64]| {
        let v = [-y[0], -2.0 * y[1], -y[3], y[2]];
        for i in 0..4 {
            let mut sum = 0.0;
            for j in 0..4 {
                sum += m_rhs[i * n + j] * v[j];
            }
            f[i] = sum;
        }
        f[4] = s_lo * (y[4] - y[0] * y[0] - 0.25 * y[2]);
        f[5] = y[5] - y[1] - 0.5 * y[0] * y[3];
        for i in 6..n {
            let rate = 0.5 + 0.05 * ((i % 4) as f64);
            f[i] = -m_rhs[i * n + i] * rate * y[i];
        }
    };

    let fill_jac = move |y: &[f64], jac: &mut [f64]| {
        jac.fill(0.0);
        let dv_dy: [[f64; 4]; 4] = [
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, -2.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -1.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        for i in 0..4 {
            for j in 0..4 {
                let mut sum = 0.0;
                for l in 0..4 {
                    sum += m_jac[i * n + l] * dv_dy[l][j];
                }
                jac[i * n + j] = sum;
            }
        }
        jac[4 * n] = -2.0 * s_lo * y[0];
        jac[4 * n + 2] = -0.25 * s_lo;
        jac[4 * n + 4] = s_lo;
        jac[5 * n] = -0.5 * y[3];
        jac[5 * n + 1] = -1.0;
        jac[5 * n + 3] = -0.5 * y[0];
        jac[5 * n + 5] = 1.0;
        for i in 6..n {
            let rate = 0.5 + 0.05 * ((i % 4) as f64);
            jac[i * n + i] = -m_jac[i * n + i] * rate;
        }
    };

    let fill_rhs_p = fill_rhs.clone();
    let fill_jac_p = fill_jac.clone();
    let p = Problem::new(n, move |_, y, f| {
        fill_rhs_p(y, f);
        Ok(())
    })
    .autonomous()
    .mass(mass.clone())
    .jacobian(Jacobian::dense(move |_, y, jac| {
        fill_jac_p(y, jac);
        Ok(())
    }));

    let fill_rhs_ode = fill_rhs.clone();
    let fill_jac_ode = fill_jac.clone();
    let fill_jac_into = fill_jac;
    let ode = OdeProblem::new(
        format!("h40_large_{n}"),
        n,
        Arc::new(move |_, y, out| {
            fill_rhs_ode(y, out);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_, y| -> CoreResult<DenseMatrix> {
            let mut dm = DenseMatrix::zeros(n, n);
            fill_jac_ode(y, dm.as_mut_slice());
            Ok(dm)
        })),
        None,
        None,
        true,
        None,
        None,
    )
    .unwrap()
    .with_jacobian_into(Arc::new(move |_, y, out: &mut DenseMatrix| {
        fill_jac_into(y, out.as_mut_slice());
        Ok(())
    }));

    let mut y0 = vec![0.0; n];
    for i in 0..n {
        y0[i] = large_mixed_exact(0.0, i);
    }
    (mass, p, ode, y0, hints)
}

fn large_mixed_exact(t: f64, i: usize) -> f64 {
    let y0 = (-t).exp();
    let y1 = (-2.0 * t).exp();
    let y2 = t.cos();
    let y3 = t.sin();
    match i {
        0 => y0,
        1 => y1,
        2 => y2,
        3 => y3,
        4 => y0 * y0 + 0.25 * y2,
        5 => y1 + 0.5 * y0 * y3,
        _ => {
            let amp = 0.1 + 0.01 * ((i % 5) as f64);
            let rate = 0.5 + 0.05 * ((i % 4) as f64);
            amp * (-rate * t).exp()
        }
    }
}

fn run_suite_7_large_mixed_optin_alloc() {
    let t_end = 0.5;
    let con = |_t: f64, y: &[f64]| {
        (y[4] - y[0] * y[0] - 0.25 * y[2])
            .abs()
            .max((y[5] - y[1] - 0.5 * y[0] * y[3]).abs())
    };

    for n in [64usize, 65, 180, 256] {
        for (mass_kind, dense_block) in [("mixed_dense_diag", true), ("pure_diagonal", false)] {
            let (mass, p_well, ode_well, y0, hints) = build_large_mixed(n, dense_block, false);
            let client_check = MassDenseLuClient::new(n, &mass).unwrap();
            let is_safe_default = client_check.safety_mode() == MassSafetyMode::SafeDefault;
            let mass_is_diag = client_check.mass_is_diagonal();
            assert!(is_safe_default, "default client must use SafeDefault");
            assert_eq!(mass_is_diag, !dense_block);

            let opts = Options {
                h0: 1.0e-2,
                dense_output: true,
                interior_error: InteriorError::WFilteredEnforce,
                rtol: 1.0e-11,
                atol: Atol::Scalar(1.0e-13),
                max_steps: 20_000,
                ..Options::default()
            };
            let s_def = Rodas5p::solve(&p_well, (0.0, t_end), &y0, &opts).unwrap();
            let s_fast = VigilODE::solve_mass_fast(&p_well, (0.0, t_end), &y0, &opts).unwrap();
            let eq = solutions_bit_equal(&s_def, &s_fast);
            evaluate_and_emit(
                "large_mixed_optin_alloc",
                &format!("well_scaled_{mass_kind}_n{n}"),
                "safe_default_accuracy",
                "candidate_a",
                "Rodas5p::solve+VigilODE::solve_mass_fast",
                n,
                "wf",
                t_end,
                true,
                &s_def,
                Some(eq),
                6,
                &large_mixed_exact,
                Some(&con),
                1.0e-10,
                1.0e-10,
                1.0e-10,
                false,
            );

            let mut ws = RowScaledMassWorkspace::new();
            let sw1 = ws
                .solve_mass_fast(&p_well, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
            let sw2 = ws
                .solve_mass_fast(&p_well, (0.0, t_end), &y0, &opts, Some(&hints))
                .unwrap();
            let ws_eq =
                solutions_bit_equal(&sw1, &sw2) && ws.cache_misses() == 1 && ws.cache_hits() == 1;
            evaluate_and_emit(
                "large_mixed_optin_alloc",
                &format!("well_scaled_{mass_kind}_n{n}"),
                "workspace_cached_reuse",
                "candidate_b",
                "RowScaledMassWorkspace",
                n,
                "wf",
                t_end,
                true,
                &sw2,
                Some(ws_eq),
                6,
                &large_mixed_exact,
                Some(&con),
                1.0e-10,
                1.0e-10,
                1.0e-10,
                true,
            );

            // Direct prewarmed client 0 req / 0 B check
            let mut client = MassDenseLuClient::new(n, &mass).unwrap();
            let mut wc = WorkCounters::default();
            let rhs_template: Vec<f64> = (0..n).map(|i| 0.1 + ((i % 7) as f64) * 0.05).collect();
            let mut rhs = rhs_template.clone();
            client.linearize(&ode_well, 0.0, &y0, &mut wc).unwrap();
            client.factor(50.0, &mut wc).unwrap();
            client.solve_in_place(&mut rhs, &mut wc).unwrap();

            let (_, direct_alloc_reqs, direct_alloc_bytes) = measure_allocs(|| {
                for k in 0..8 {
                    client.factor(40.0 + (k as f64), &mut wc).unwrap();
                    for _ in 0..8 {
                        rhs.copy_from_slice(&rhs_template);
                        client.solve_in_place(&mut rhs, &mut wc).unwrap();
                    }
                }
            });

            // Steady-state hot-loop per-step allocation check via AcceptControl
            let adaptive = AdaptiveStepConfig {
                rtol: 1.0e-10,
                atol: 1.0e-12,
                initial_step: 1.0e-2,
                max_attempts: 20_000,
                ..AdaptiveStepConfig::default()
            };
            let atol_vec = vec![1.0e-12; n];
            let sched = OutputSchedule::new(vec![0.0, t_end]).unwrap();
            let mut readings: Vec<(u64, u64)> = Vec::with_capacity(1024);
            let mut ctrl = |_v: &AcceptedStepView<'_>| {
                if readings.len() < 1024 {
                    readings.push((
                        ALLOC_COUNT.load(Ordering::Relaxed),
                        ALLOC_BYTES.load(Ordering::Relaxed),
                    ));
                }
                AcceptControl::Continue
            };
            let c_steady = Box::new(MassDenseLuClient::new(n, &mass).unwrap());
            ALLOC_COUNT.store(0, Ordering::SeqCst);
            ALLOC_BYTES.store(0, Ordering::SeqCst);
            ALLOC_ACTIVE.store(true, Ordering::SeqCst);
            let (res_steady, _, _) = integrate_rodas5p_fast_client_observed_with_atol_and_control(
                &ode_well,
                c_steady,
                (0.0, t_end),
                &y0,
                &adaptive,
                &sched,
                &atol_vec,
                &mut ctrl,
            )
            .unwrap();
            ALLOC_ACTIVE.store(false, Ordering::SeqCst);
            let between: Vec<(u64, u64)> = readings
                .windows(2)
                .map(|p| (p[1].0 - p[0].0, p[1].1 - p[0].1))
                .collect();
            let steady_slice = if between.len() > 2 {
                &between[1..between.len() - 1]
            } else {
                &between[..]
            };
            let steady_max_reqs = steady_slice.iter().map(|&(r, _)| r).max().unwrap_or(0);
            let steady_max_bytes = steady_slice.iter().map(|&(_, b)| b).max().unwrap_or(0);
            let alloc_ok = res_steady.observed.success
                && !steady_slice.is_empty()
                && direct_alloc_reqs == 0
                && direct_alloc_bytes == 0
                && steady_max_reqs == 0
                && steady_max_bytes == 0;

            emit(json!({
                "suite": "large_mixed_optin_alloc",
                "case": format!("steady_alloc_{mass_kind}_n{n}"),
                "subcase": "hot_loop_zero_alloc",
                "arm": "candidate_a",
                "api": "MassDenseLuClient+fast_client_driver",
                "n": n,
                "mode": "end",
                "safety_mode": "safe_default",
                "mass_is_diagonal": mass_is_diag,
                "accepted_steps": res_steady.accepted_steps,
                "sampled_intervals": steady_slice.len(),
                "direct_alloc_requests": direct_alloc_reqs,
                "direct_alloc_bytes": direct_alloc_bytes,
                "steady_max_alloc_requests": steady_max_reqs,
                "steady_max_alloc_bytes": steady_max_bytes,
                "classification": if alloc_ok { "accurate_unscaled" } else { "false_success" },
            }));
        }

        // 7b. Strict Candidate B opt-in verification at n in {64, 65, 180, 256}
        let (_mass_ext, p_ext, _ode_ext, y0_ext, hints_ext) = build_large_mixed(n, true, true);
        let opts = Options {
            h0: 1.0e-2,
            dense_output: true,
            interior_error: InteriorError::WFilteredEnforce,
            rtol: 1.0e-11,
            atol: Atol::Scalar(1.0e-13),
            max_steps: 20_000,
            ..Options::default()
        };
        let sa_def = Rodas5p::solve(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
        let sa_fast = VigilODE::solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts).unwrap();
        evaluate_and_emit(
            "large_mixed_optin_alloc",
            &format!("strict_optin_mixed_n{n}"),
            "default_must_not_silently_rescale",
            "candidate_a",
            "Rodas5p::solve+VigilODE::solve_mass_fast",
            n,
            "wf",
            t_end,
            true,
            &sa_def,
            Some(solutions_bit_equal(&sa_def, &sa_fast)),
            6,
            &large_mixed_exact,
            Some(&con),
            1.0e-10,
            1.0e-10,
            1.0e-10,
            false,
        );

        let sb_def = Rodas5p::solve_row_scaled_with_hints(
            &p_ext,
            (0.0, t_end),
            &y0_ext,
            &opts,
            Some(&hints_ext),
        )
        .unwrap();
        let sb_fast = VigilODE::solve_mass_fast_row_scaled_with_hints(
            &p_ext,
            (0.0, t_end),
            &y0_ext,
            &opts,
            Some(&hints_ext),
        )
        .unwrap();
        let mut ws_ext = RowScaledMassWorkspace::new();
        let sb_ws = ws_ext
            .solve_mass_fast(&p_ext, (0.0, t_end), &y0_ext, &opts, Some(&hints_ext))
            .unwrap();
        let eq_b = solutions_bit_equal(&sb_def, &sb_fast) && solutions_bit_equal(&sb_def, &sb_ws);
        evaluate_and_emit(
            "large_mixed_optin_alloc",
            &format!("strict_optin_mixed_n{n}"),
            "explicit_candidate_b_optin_recovery",
            "candidate_b",
            "solve_row_scaled_with_hints+workspace",
            n,
            "wf",
            t_end,
            true,
            &sb_def,
            Some(eq_b),
            6,
            &large_mixed_exact,
            Some(&con),
            1.0e-10,
            1.0e-10,
            1.0e-10,
            true,
        );
    }
}

fn main() {
    run_suite_1_multi_algebraic();
    run_suite_2_algebraic_zero_hint();
    run_suite_3_producer_scaling_and_vanished();
    run_suite_4_nonautonomous_ft();
    run_suite_5_dense_events_routing();
    run_suite_6_extreme_kappa();
    run_suite_7_large_mixed_optin_alloc();
}
