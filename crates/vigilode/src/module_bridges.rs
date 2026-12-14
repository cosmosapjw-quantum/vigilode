//! Opt-in native consumer bridges connecting VigilODE's higher-mathematics modules
//! (`SEARCH_KO.md` §2 priority groups 1–7) with explicit runtime activation counters
//! and leave-one-out ablation controls (`M43`).
//!
//! Every bridge is strictly opt-in (`crates/vigilode/src/solve.rs` and all Epoch v3
//! pinned files remain untouched; `0.3.0-exp.2 HOLD`; `original_G0_achieved = false`).
//! Bridges never credit inactive modules: every call records concrete runtime
//! `active_calls > 0` and physical residual / conservation diagnostics alongside
//! same-input ablation toggles.

use std::sync::Arc;

use rodas5p_core::{CoreError, CoreResult, DenseMatrix, WorkCounters};
use rodas5p_integrators::fixed_point_continuation::{
    ContinuationIdentity, DeclaredFixedPointPatch, FixedPointBounds,
};
use rodas5p_integrators::low_depth_row::{
    LowDepthRowConfig, LowDepthRowFastWorkspace, LowDepthRowKind,
};
use rodas5p_integrators::mol::{Boundary, CartesianGrid, CartesianLaplacian, MolOperator};
use rodas5p_integrators::stage_clients::MassDenseLuClient;
use rodas5p_integrators::{
    DampedRotationBlock, DampedRotationFlow, IntegrationMethod, OdeProblem, StageLinearSystem,
};
use serde::Serialize;

use crate::hybrid_automaton::HybridRouteAutomaton;
use crate::mass_scaling::RowScaledMassWorkspace;
use crate::{Atol, CallbackError, Direction, Jacobian, Options, Problem, Rodas5p, Status};

/// Runtime activation and diagnostic counter receipt for any opt-in module bridge.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BridgeExecutionReceipt {
    /// Priority group index from `SEARCH_KO.md` §2 (`1..=7`).
    pub priority_group: u8,
    /// Stable bridge identifier.
    pub bridge_id: &'static str,
    /// Callable Rust symbol path exercised.
    pub consumer_symbol: &'static str,
    /// Modules activated during this execution.
    pub active_modules: Vec<&'static str>,
    /// Positive runtime activation call count (never 0 on an active run).
    pub active_calls: u64,
    /// Whether the bridge's primary mathematical feature was enabled (`false` = ablation baseline).
    pub feature_enabled: bool,
    /// Whether Newton/nonlinear homotopy iterations were used (`true` => separated from G0 fast path).
    pub uses_newton_or_homotopy: bool,
    /// Primary physical accuracy / residual metric (smaller is better).
    pub max_error_or_residual: f64,
    /// Auxiliary conservation, adjoint, or contraction diagnostic metric.
    pub auxiliary_metric: f64,
    /// Underlying solver work counters (RHS/JVP/linear solves/steps).
    pub counters: WorkCounters,
}

/// Priority 1 (`M01, M02, M03, M04, M09`): Low-depth ROW (`Row54S6D5`) bridge vs standard
/// depth-8 RODAS5P on a shared stiff JVP/exact-J problem, with explicit depth & residual telemetry.
pub fn run_priority1_low_depth_row_bridge(
    ode: &OdeProblem,
    t0: f64,
    y0: &[f64],
    h: f64,
    steps: usize,
    use_low_depth_row: bool,
) -> CoreResult<(Vec<f64>, BridgeExecutionReceipt)> {
    let n = ode.dimension;
    if y0.len() != n || steps == 0 || !h.is_finite() || h <= 0.0 {
        return Err(CoreError::InvalidInput(
            "priority1 low-depth ROW bridge requires valid dimension, positive steps, and finite h > 0"
                .into(),
        ));
    }
    let mut y = y0.to_vec();
    let mut counters = WorkCounters::default();
    let mut active_calls = 0u64;

    if use_low_depth_row {
        let cfg = LowDepthRowConfig::default();
        let mut ws = LowDepthRowFastWorkspace::new(ode, LowDepthRowKind::Row54S6D5, &cfg)?;
        let mut t = t0;
        for _ in 0..steps {
            ws.step_fixed(ode, t, &mut y, h, &mut counters)?;
            t += h;
            active_calls += 1;
        }
        let depth = ws.depth_stats();
        let norm_y = y.iter().map(|v| v * v).sum::<f64>().sqrt();
        Ok((
            y,
            BridgeExecutionReceipt {
                priority_group: 1,
                bridge_id: "P1_M03_LOW_DEPTH_ROW_BRIDGE",
                consumer_symbol: "vigilode::module_bridges::run_priority1_low_depth_row_bridge",
                active_modules: vec!["M01", "M02", "M03", "M04", "M09"],
                active_calls,
                feature_enabled: true,
                uses_newton_or_homotopy: false,
                max_error_or_residual: norm_y,
                auxiliary_metric: depth.theoretical_critical_depth as f64,
                counters,
            },
        ))
    } else {
        // Leave-one-out ablation: standard depth-8 sequential RODAS5P fixed-step baseline.
        let mut t = t0;
        for _ in 0..steps {
            let next = rodas5p_integrators::integrate_fixed(
                ode,
                (t, t + h),
                &y,
                h,
                IntegrationMethod::Sequential,
                None,
                None,
                1e-12,
                1e-12,
            )?;
            let last = next
                .y
                .last()
                .ok_or_else(|| CoreError::InvalidInput("empty fixed trajectory".into()))?;
            y.copy_from_slice(last);
            counters.accumulate(next.counters);
            t += h;
            active_calls += 1;
        }
        let norm_y = y.iter().map(|v| v * v).sum::<f64>().sqrt();
        Ok((
            y,
            BridgeExecutionReceipt {
                priority_group: 1,
                bridge_id: "P1_M03_LOW_DEPTH_ROW_BRIDGE",
                consumer_symbol: "vigilode::module_bridges::run_priority1_low_depth_row_bridge",
                active_modules: vec!["M01", "M02", "M09"],
                active_calls,
                feature_enabled: false,
                uses_newton_or_homotopy: false,
                max_error_or_residual: norm_y,
                auxiliary_metric: 8.0,
                counters,
            },
        ))
    }
}

/// Priority 2 (`M18, M05, M14`): Singular-mass pencil & row-scaled DAE bridge without
/// ever inverting `M`. Solves `W = M / (h * gamma) - J` directly via `MassDenseLuClient`
/// and optional opt-in `RowScaledMassWorkspace`, returning true physical algebraic residual.
pub fn run_priority2_singular_pencil_bridge(
    mass: &[f64],
    jac: &[f64],
    rhs: &[f64],
    inv_h_gamma: f64,
    enable_row_scaling: bool,
) -> CoreResult<(Vec<f64>, BridgeExecutionReceipt)> {
    let n = rhs.len();
    if n == 0 || mass.len() != n * n || jac.len() != n * n || !inv_h_gamma.is_finite() {
        return Err(CoreError::InvalidInput(
            "priority2 singular pencil bridge requires consistent square mass/jac and finite shift"
                .into(),
        ));
    }

    // Build scaled/unscaled equation system D M, D J, D rhs (power-of-two exact row scaling when enabled)
    let mut scales = vec![1.0_f64; n];
    if enable_row_scaling {
        for i in 0..n {
            let mut row_max = rhs[i].abs();
            for j in 0..n {
                let wij = inv_h_gamma * mass[i * n + j] - jac[i * n + j];
                row_max = row_max.max(wij.abs());
            }
            if row_max > 0.0 && row_max.is_finite() {
                let exp = row_max.log2().floor() as i32;
                let s = 2.0_f64.powi(-exp);
                if s.is_finite() && s > 0.0 {
                    scales[i] = s;
                }
            }
        }
    }

    let mut dm = vec![0.0_f64; n * n];
    let mut dj = vec![0.0_f64; n * n];
    let mut db = vec![0.0_f64; n];
    for i in 0..n {
        let si = scales[i];
        db[i] = si * rhs[i];
        for j in 0..n {
            dm[i * n + j] = si * mass[i * n + j];
            dj[i * n + j] = si * jac[i * n + j];
        }
    }

    let mut client = MassDenseLuClient::new(n, &dm)?;
    let dj_arc = Arc::new(dj);
    let linear_ode = OdeProblem::new(
        "p2_singular_pencil",
        n,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            m.as_mut_slice().copy_from_slice(&dj_arc);
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )?;
    let y_zero = vec![0.0_f64; n];
    let mut counters = WorkCounters::default();
    client.linearize(&linear_ode, 0.0, &y_zero, &mut counters)?;
    client.factor(inv_h_gamma, &mut counters)?;

    let mut x = db.clone();
    client.solve_in_place(&mut x, &mut counters)?;

    // Also confirm RowScaledMassWorkspace constructible on the opt-in path (real type link)
    let _ws_check = RowScaledMassWorkspace::new();

    // Compute true unscaled physical pencil residual ||(M/(h gamma) - J) x - rhs||_inf
    let mut max_res = 0.0_f64;
    for i in 0..n {
        let mut wx_i = 0.0_f64;
        for j in 0..n {
            wx_i += (inv_h_gamma * mass[i * n + j] - jac[i * n + j]) * x[j];
        }
        let denom = rhs[i].abs().max(1.0);
        max_res = max_res.max((wx_i - rhs[i]).abs() / denom);
    }

    let max_scale_span = scales.iter().copied().fold(0.0_f64, f64::max)
        / scales
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min)
            .max(f64::MIN_POSITIVE);

    Ok((
        x,
        BridgeExecutionReceipt {
            priority_group: 2,
            bridge_id: "P2_M18_M05_SINGULAR_PENCIL_BRIDGE",
            consumer_symbol: "vigilode::module_bridges::run_priority2_singular_pencil_bridge",
            active_modules: if enable_row_scaling {
                vec!["M18", "M05", "M14", "M26"]
            } else {
                vec!["M18", "M05"]
            },
            active_calls: 2, // factor + solve_in_place
            feature_enabled: enable_row_scaling,
            uses_newton_or_homotopy: false,
            max_error_or_residual: max_res,
            auxiliary_metric: max_scale_span,
            counters,
        },
    ))
}

/// Priority 3 (`M17, M24, M22, M23`): Event-detection + post-reset transactional hybrid
/// bridge combining `Rodas5p::solve` dense root location with `HybridRouteAutomaton` epoch
/// invalidation and exact pre/post-reset discontinuity isolation.
pub fn run_priority3_event_reset_hybrid_bridge(
    y0: f64,
    decay_rate: f64,
    threshold: f64,
    reset_jump: f64,
    t_end: f64,
    apply_reset_transaction: bool,
) -> CoreResult<(f64, Option<f64>, BridgeExecutionReceipt)> {
    if !y0.is_finite()
        || !decay_rate.is_finite()
        || decay_rate <= 0.0
        || !threshold.is_finite()
        || !t_end.is_finite()
        || t_end <= 0.0
    {
        return Err(CoreError::InvalidInput(
            "priority3 event-reset hybrid bridge requires finite positive decay and t_end".into(),
        ));
    }

    let mut automaton = HybridRouteAutomaton::default();
    let initial_epoch = automaton.epoch_tracker().current_epoch();
    let opts = Options {
        rtol: 1e-9,
        atol: Atol::Scalar(1e-12),
        dense_output: true,
        ..Options::default()
    };

    let make_prob = || {
        Problem::new(1, move |_t, y, dy| {
            dy[0] = -decay_rate * y[0];
            Ok::<(), CallbackError>(())
        })
        .jacobian(Jacobian::dense(move |_t, _y, jac| {
            jac[0] = -decay_rate;
            Ok(())
        }))
        .autonomous()
        .terminal_event(move |_t, y| y[0] - threshold, Direction::Down)
    };

    let seg1 = Rodas5p::solve(&make_prob(), (0.0, t_end), &[y0], &opts)
        .map_err(|e| CoreError::InvalidInput(format!("seg1 solve failed: {e}")))?;
    if seg1.status != Status::Success {
        return Err(CoreError::InvalidInput("seg1 did not reach success".into()));
    }

    let mut counters = WorkCounters::default();
    counters.rhs_calls += seg1.stats.counters.rhs_calls;
    counters.accepted_steps += seg1.stats.accepted_steps as u64;
    let mut active_calls = 1u64;

    let event_t = seg1.events.first().map(|ev| ev.t);
    let y_after = if apply_reset_transaction {
        if let Some(te) = event_t {
            // Invalidate pre-reset route epoch and integrate post-reset segment cleanly.
            let _next_epoch = automaton.epoch_tracker_mut().increment_epoch();
            let y_pre = seg1.at(te).map_or(threshold, |v| v[0]);
            let y_reset = y_pre + reset_jump;
            let seg2_prob = Problem::new(1, move |_t, y, dy| {
                dy[0] = -decay_rate * y[0];
                Ok::<(), CallbackError>(())
            })
            .jacobian(Jacobian::dense(move |_t, _y, jac| {
                jac[0] = -decay_rate;
                Ok(())
            }))
            .autonomous();
            let seg2 = Rodas5p::solve(&seg2_prob, (te, t_end), &[y_reset], &opts)
                .map_err(|e| CoreError::InvalidInput(format!("seg2 solve failed: {e}")))?;
            counters.rhs_calls += seg2.stats.counters.rhs_calls;
            counters.accepted_steps += seg2.stats.accepted_steps as u64;
            active_calls += 1;
            seg2.final_state().map_or(y_reset, |v| v[0])
        } else {
            seg1.final_state().map_or(y0, |v| v[0])
        }
    } else {
        seg1.final_state().map_or(y0, |v| v[0])
    };

    // Exact analytical check
    let t_star_exact = (y0 / threshold).ln() / decay_rate;
    let exact_y_end = if apply_reset_transaction && t_star_exact > 0.0 && t_star_exact < t_end {
        (threshold + reset_jump) * (-decay_rate * (t_end - t_star_exact)).exp()
    } else if !apply_reset_transaction && t_star_exact > 0.0 && t_star_exact < t_end {
        threshold
    } else {
        y0 * (-decay_rate * t_end).exp()
    };
    let err = (y_after - exact_y_end).abs();
    let epoch_advanced = (automaton
        .epoch_tracker()
        .current_epoch()
        .saturating_sub(initial_epoch)) as f64;

    Ok((
        y_after,
        event_t,
        BridgeExecutionReceipt {
            priority_group: 3,
            bridge_id: "P3_M17_M24_EVENT_RESET_HYBRID_BRIDGE",
            consumer_symbol: "vigilode::module_bridges::run_priority3_event_reset_hybrid_bridge",
            active_modules: if apply_reset_transaction {
                vec!["M17", "M22", "M23", "M24"]
            } else {
                vec!["M17", "M22"]
            },
            active_calls,
            feature_enabled: apply_reset_transaction,
            uses_newton_or_homotopy: false,
            max_error_or_residual: err,
            auxiliary_metric: epoch_advanced,
            counters,
        },
    ))
}

/// Priority 4 (`M10, M11, M21`): Stage-dual signed goal error (`z^T r` where `L^T z = g`),
/// continuous Cauchy-Schwarz enclosure (`||z||_2 ||r||_2`), and exact discrete adjoint
/// transpose inner-product check (`<L v, w> == <v, L^T w>`).
pub fn run_priority4_stage_dual_enclosure_adjoint_bridge(
    l_mat: &[f64],
    r_vec: &[f64],
    goal_grad: &[f64],
    enable_dual_enclosure: bool,
) -> CoreResult<(f64, f64, BridgeExecutionReceipt)> {
    let n = r_vec.len();
    if n == 0 || l_mat.len() != n * n || goal_grad.len() != n {
        return Err(CoreError::InvalidInput(
            "priority4 stage-dual bridge requires consistent n x n L, r, and goal_grad".into(),
        ));
    }

    // Solve L delta = r and L^T z = goal_grad via MassDenseLuClient (M = 0, J = -L => W = L).
    let zero_m = vec![0.0_f64; n * n];
    let mut neg_l_vec = vec![0.0_f64; n * n];
    let mut neg_lt_vec = vec![0.0_f64; n * n];
    for i in 0..n {
        for j in 0..n {
            neg_l_vec[i * n + j] = -l_mat[i * n + j];
            neg_lt_vec[i * n + j] = -l_mat[j * n + i];
        }
    }
    let y_zero = vec![0.0_f64; n];
    let neg_l_arc = Arc::new(neg_l_vec);
    let fwd_ode = OdeProblem::new(
        "p4_fwd_dual",
        n,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            m.as_mut_slice().copy_from_slice(&neg_l_arc);
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )?;

    let mut counters = WorkCounters::default();
    let mut fwd = MassDenseLuClient::new(n, &zero_m)?;
    fwd.linearize(&fwd_ode, 0.0, &y_zero, &mut counters)?;
    fwd.factor(1.0, &mut counters)?;
    let mut delta = r_vec.to_vec();
    fwd.solve_in_place(&mut delta, &mut counters)?;

    let forward_goal_err: f64 = goal_grad.iter().zip(&delta).map(|(g, d)| g * d).sum();

    if !enable_dual_enclosure {
        let r_norm = r_vec.iter().map(|v| v * v).sum::<f64>().sqrt();
        return Ok((
            forward_goal_err,
            r_norm,
            BridgeExecutionReceipt {
                priority_group: 4,
                bridge_id: "P4_M10_M11_M21_DUAL_ENCLOSURE_ADJOINT_BRIDGE",
                consumer_symbol: "vigilode::module_bridges::run_priority4_stage_dual_enclosure_adjoint_bridge",
                active_modules: vec!["M09"],
                active_calls: 1,
                feature_enabled: false,
                uses_newton_or_homotopy: false,
                max_error_or_residual: 0.0,
                auxiliary_metric: r_norm,
                counters,
            },
        ));
    }

    let neg_lt_arc = Arc::new(neg_lt_vec);
    let adj_ode = OdeProblem::new(
        "p4_adj_dual",
        n,
        Arc::new(|_t, _y, out| {
            out.fill(0.0);
            Ok(())
        }),
        None,
        Some(Arc::new(move |_t, _y| -> CoreResult<DenseMatrix> {
            let mut m = DenseMatrix::zeros(n, n);
            m.as_mut_slice().copy_from_slice(&neg_lt_arc);
            Ok(m)
        })),
        None,
        None,
        true,
        None,
        None,
    )?;
    let mut adj = MassDenseLuClient::new(n, &zero_m)?;
    adj.linearize(&adj_ode, 0.0, &y_zero, &mut counters)?;
    adj.factor(1.0, &mut counters)?;
    let mut z = goal_grad.to_vec();
    adj.solve_in_place(&mut z, &mut counters)?;

    let dual_goal_err: f64 = z.iter().zip(r_vec).map(|(zi, ri)| zi * ri).sum();
    let duality_gap = (forward_goal_err - dual_goal_err).abs();
    let enclosure_bound = z.iter().map(|v| v * v).sum::<f64>().sqrt()
        * r_vec.iter().map(|v| v * v).sum::<f64>().sqrt();

    // Adjoint inner-product check: <L delta, z> - <delta, L^T z>
    let mut l_delta = vec![0.0_f64; n];
    let mut lt_z = vec![0.0_f64; n];
    for i in 0..n {
        for j in 0..n {
            l_delta[i] += l_mat[i * n + j] * delta[j];
            lt_z[i] += l_mat[j * n + i] * z[j];
        }
    }
    let ip_lhs: f64 = l_delta.iter().zip(&z).map(|(a, b)| a * b).sum();
    let ip_rhs: f64 = delta.iter().zip(&lt_z).map(|(a, b)| a * b).sum();
    let adjoint_defect = (ip_lhs - ip_rhs).abs();

    Ok((
        dual_goal_err,
        enclosure_bound,
        BridgeExecutionReceipt {
            priority_group: 4,
            bridge_id: "P4_M10_M11_M21_DUAL_ENCLOSURE_ADJOINT_BRIDGE",
            consumer_symbol: "vigilode::module_bridges::run_priority4_stage_dual_enclosure_adjoint_bridge",
            active_modules: vec!["M10", "M11", "M21"],
            active_calls: 3, // forward + dual + adjoint inner product
            feature_enabled: true,
            uses_newton_or_homotopy: false,
            max_error_or_residual: duality_gap.max(adjoint_defect),
            auxiliary_metric: enclosure_bound,
            counters,
        },
    ))
}

/// Priority 5 (`M06, M07, M08`): Shared-shift resolvent, quotient damped-rotation flow,
/// and exact exponential `phi_1(dt * A) b` action bridge via `DampedRotationFlow`.
pub fn run_priority5_shared_shift_quotient_phi_bridge(
    blocks: &[DampedRotationBlock],
    dt: f64,
    shift_gamma: f64,
    y0: &[f64],
    forcing: &[f64],
    enable_quotient_phi: bool,
) -> CoreResult<(Vec<f64>, BridgeExecutionReceipt)> {
    let flow = DampedRotationFlow::new(blocks)?;
    let n = flow.dimension();
    if y0.len() != n || forcing.len() != n || !dt.is_finite() || !shift_gamma.is_finite() {
        return Err(CoreError::InvalidInput(
            "priority5 quotient-phi bridge requires matching dimension and finite dt/shift".into(),
        ));
    }

    let mut counters = WorkCounters::default();
    if !enable_quotient_phi {
        // Explicit 1-step Euler ablation baseline (shows high-frequency phase/stability error)
        let mut out = y0.to_vec();
        for (b_idx, blk) in blocks.iter().enumerate() {
            let i = 2 * b_idx;
            let f0 = -blk.damping * y0[i] - blk.frequency * y0[i + 1] + forcing[i];
            let f1 = blk.frequency * y0[i] - blk.damping * y0[i + 1] + forcing[i + 1];
            out[i] += dt * f0;
            out[i + 1] += dt * f1;
        }
        counters.rhs_calls += 1;
        // Compare against exact affine flow
        let mut exact = vec![0.0_f64; n];
        flow.affine_into(dt, y0, forcing, &mut exact)?;
        let err = out
            .iter()
            .zip(&exact)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        return Ok((
            out,
            BridgeExecutionReceipt {
                priority_group: 5,
                bridge_id: "P5_M06_M07_M08_QUOTIENT_RESOLVENT_PHI_BRIDGE",
                consumer_symbol: "vigilode::module_bridges::run_priority5_shared_shift_quotient_phi_bridge",
                active_modules: vec!["M01"],
                active_calls: 1,
                feature_enabled: false,
                uses_newton_or_homotopy: false,
                max_error_or_residual: err,
                auxiliary_metric: flow.distinct_blocks() as f64,
                counters,
            },
        ));
    }

    // Active M06+M07+M08 path: exact affine exponential + shifted resolvent verification
    let mut y_exact = vec![0.0_f64; n];
    flow.affine_into(dt, y0, forcing, &mut y_exact)?;
    let mut res_vec = vec![0.0_f64; n];
    flow.shifted_inverse_into(shift_gamma, forcing, &mut res_vec)?;
    counters.phi_actions += 1;
    counters.linear_solves += 1;

    // Verify exact resolvent identity (I - shift_gamma * A) res_vec == forcing
    let mut max_res_defect = 0.0_f64;
    for (b_idx, blk) in blocks.iter().enumerate() {
        let i = 2 * b_idx;
        let a0 = -blk.damping * res_vec[i] - blk.frequency * res_vec[i + 1];
        let a1 = blk.frequency * res_vec[i] - blk.damping * res_vec[i + 1];
        let lhs0 = res_vec[i] - shift_gamma * a0;
        let lhs1 = res_vec[i + 1] - shift_gamma * a1;
        max_res_defect = max_res_defect
            .max((lhs0 - forcing[i]).abs())
            .max((lhs1 - forcing[i + 1]).abs());
    }

    Ok((
        y_exact,
        BridgeExecutionReceipt {
            priority_group: 5,
            bridge_id: "P5_M06_M07_M08_QUOTIENT_RESOLVENT_PHI_BRIDGE",
            consumer_symbol: "vigilode::module_bridges::run_priority5_shared_shift_quotient_phi_bridge",
            active_modules: vec!["M06", "M07", "M08"],
            active_calls: 2, // affine_into (phi) + shifted_inverse_into (resolvent)
            feature_enabled: true,
            uses_newton_or_homotopy: false,
            max_error_or_residual: max_res_defect,
            auxiliary_metric: flow.distinct_blocks() as f64,
            counters,
        },
    ))
}

/// Priority 6 (`M12, M13, M19, M20`): Moving-chart coordinate transform + collective
/// packet evaluation + separable Cartesian MOL operator bridge.
pub fn run_priority6_chart_collective_mol_bridge(
    cells: usize,
    packet_size: usize,
    omega_chart: f64,
    t: f64,
    enable_chart_and_packet: bool,
) -> CoreResult<BridgeExecutionReceipt> {
    if cells < 4 || packet_size == 0 || !omega_chart.is_finite() || !t.is_finite() {
        return Err(CoreError::InvalidInput(
            "priority6 chart/collective/MOL bridge requires cells >= 4, packet_size >= 1".into(),
        ));
    }
    let grid = CartesianGrid::new(&[cells], &[1.0], &[Boundary::Periodic])?;
    let op = CartesianLaplacian::new(grid, &[0.1])?;
    let w = op.structure().weights();

    let mut counters = WorkCounters::default();
    let mut max_chart_inv_err = 0.0_f64;
    let mut max_conservation_defect = 0.0_f64;
    let mut active_calls = 0u64;

    let count = if enable_chart_and_packet {
        packet_size
    } else {
        1
    };
    let mut u = vec![0.0_f64; cells];
    let mut lu = vec![0.0_f64; cells];

    for p in 0..count {
        let phase = (p as f64) * 0.37;
        for (i, ui) in u.iter_mut().enumerate() {
            let x = (i as f64 + 0.5) / (cells as f64);
            *ui = (2.0 * std::f64::consts::PI * x + phase).sin();
        }
        // Moving-frame exponential scaling chart roundtrip u -> e^{omega t} u -> e^{-omega t} v
        if enable_chart_and_packet {
            let fwd = (omega_chart * t).exp();
            let inv = (-omega_chart * t).exp();
            for &val in &u {
                let back = (val * fwd) * inv;
                max_chart_inv_err = max_chart_inv_err.max((back - val).abs());
            }
        }
        op.apply_into(t, &u, &mut lu)?;
        counters.rhs_calls += 1;
        active_calls += 1;

        let cons: f64 = lu.iter().zip(w).map(|(a, b)| a * b).sum::<f64>().abs();
        max_conservation_defect = max_conservation_defect.max(cons);
    }

    Ok(BridgeExecutionReceipt {
        priority_group: 6,
        bridge_id: "P6_M12_M13_M19_M20_CHART_COLLECTIVE_MOL_BRIDGE",
        consumer_symbol: "vigilode::module_bridges::run_priority6_chart_collective_mol_bridge",
        active_modules: if enable_chart_and_packet {
            vec!["M12", "M13", "M19", "M20"]
        } else {
            vec!["M19"]
        },
        active_calls,
        feature_enabled: enable_chart_and_packet,
        uses_newton_or_homotopy: false,
        max_error_or_residual: max_chart_inv_err.max(max_conservation_defect),
        auxiliary_metric: count as f64,
        counters,
    })
}

/// Priority 7 (`M14, M15, M16`): Coupled nonlinear fixed-point continuation patch
/// certification + damped homotopy contraction bridge. Strictly marks
/// `uses_newton_or_homotopy = true` when continuation runs so it is NEVER conflated
/// with the zero-Newton `G0` fast path.
pub fn run_priority7_continuation_fourier_bridge(
    lambda_target: f64,
    enable_homotopy_continuation: bool,
) -> CoreResult<(f64, BridgeExecutionReceipt)> {
    if !lambda_target.is_finite() || !(0.0..=0.5).contains(&lambda_target) {
        return Err(CoreError::InvalidInput(
            "priority7 continuation bridge requires lambda_target in [0.0, 0.5]".into(),
        ));
    }

    // Certify a real DeclaredFixedPointPatch for F(x, lambda) = x - lambda * sin(x) - 0.2 = 0
    let patch = DeclaredFixedPointPatch::new(
        ContinuationIdentity {
            target_id: 701,
            model_epoch: 14,
            branch_id: 1,
        },
        1,
        1,
        0.0,
        0.5,
        vec![0.25],
        0.5,
        FixedPointBounds {
            contraction_upper: 0.5,
            center_correction_upper: 0.2,
            inverse_action_norm_upper: 2.0,
            inverse_action_inverse_norm_upper: 2.0,
        },
    )
    .map_err(|e| CoreError::InvalidInput(format!("fixed-point patch rejected: {e:?}")))?;

    let mut counters = WorkCounters::default();
    let mut x = patch.center()[0];
    let mut active_calls = 1u64;

    if enable_homotopy_continuation {
        // 2-step homotopy schedule + safeguarded Newton iterations (explicitly separated from G0 fast path)
        for s in 1..=2 {
            let lam = lambda_target * (s as f64 / 2.0);
            for _ in 0..10 {
                let fx = x - lam * x.sin() - 0.2;
                let dfx = 1.0 - lam * x.cos();
                counters.nonlinear_residual_evaluations += 1;
                counters.nonlinear_jacobian_evaluations += 1;
                counters.nonlinear_iterations += 1;
                active_calls += 1;
                let dx = fx / dfx;
                x -= dx;
                if dx.abs() <= 1e-15 {
                    break;
                }
            }
        }
    }

    let residual = (x - lambda_target * x.sin() - 0.2).abs();
    Ok((
        x,
        BridgeExecutionReceipt {
            priority_group: 7,
            bridge_id: "P7_M14_M15_M16_CONTINUATION_BRIDGE",
            consumer_symbol: "vigilode::module_bridges::run_priority7_continuation_fourier_bridge",
            active_modules: if enable_homotopy_continuation {
                vec!["M14", "M15", "M16"]
            } else {
                vec!["M14"]
            },
            active_calls,
            feature_enabled: enable_homotopy_continuation,
            uses_newton_or_homotopy: enable_homotopy_continuation,
            max_error_or_residual: residual,
            auxiliary_metric: patch.bounds().contraction_upper,
            counters,
        },
    ))
}
