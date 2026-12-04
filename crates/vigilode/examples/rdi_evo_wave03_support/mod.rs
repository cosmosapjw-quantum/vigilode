//! Native C8 runner for VIGILODE-EVO-v1.0 wave03 (train + diagnostic splits, fresh & reuse,
//! plain / callbacks / allocation audit modes).
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use rodas5p_core::{
    CoreResult, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
    sparse_direct::SparseLuPath,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, OdeProblem, OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
    StageLinearSystem,
    evo_wave01::SplitTimeDerivativeFn,
    evo_wave02::{PhiSourceConfig, PhiSourceWorkspace, validate_symmetric_nonpositive_sparse},
    evo_wave03::{
        DenseDefectConfig, DenseDefectRunner, PhiSourceW3Config, PhiSourceW3Workspace,
        ResidualLiftW3Config, ResidualLiftW3Workspace,
    },
    integrate_rodas5p_mf_fast_observed,
    stage_clients::{SparseLuStageClient, assembly::SparsityPattern as ClientPattern},
};
use serde_json::{Value, json};

use crate::{
    instrumentation::{self, Callback, CallbackTimers, Phase, TimedLinear},
    models,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;
type RhsCallback = Arc<dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;
type JvpCallback = Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>;

const H2_REFS: &str = include_str!("../../../../research/vigilode_rdi/H2/REFERENCES.json");

struct Measurement {
    seconds: f64,
    allocation: Value,
}

impl Measurement {
    fn value(&self) -> Value {
        json!({ "seconds": self.seconds, "rust_allocation": self.allocation })
    }
}

fn measure<T>(phase: Phase, audit: bool, f: impl FnOnce() -> R<T>) -> R<(T, Measurement)> {
    let before = instrumentation::allocation_snapshot(phase);
    let guard = instrumentation::enter(phase);
    let t0 = Instant::now();
    let out = f();
    let seconds = t0.elapsed().as_secs_f64();
    drop(guard);
    let allocation = instrumentation::allocation_delta(phase, before, audit);
    Ok((
        out?,
        Measurement {
            seconds,
            allocation,
        },
    ))
}

fn mat2_mv(m: [[f64; 2]; 2], x: &[f64]) -> [f64; 2] {
    [
        m[0][0] * x[0] + m[0][1] * x[1],
        m[1][0] * x[0] + m[1][1] * x[1],
    ]
}

struct CaseSpec {
    name: String,
    split: &'static str,
    n: usize,
    tf: f64,
    y0: Vec<f64>,
    times: Vec<f64>,
    lp: SparseLinearPart,
    client_pat: ClientPattern,
    imex: ImexSplitProblem,
    full: OdeProblem,
    df_dt: Option<SplitTimeDerivativeFn>,
    fixed_l_supported: bool,
    unsupported_reason: Option<&'static str>,
}

fn build_synthetic_train(name: &str) -> R<CaseSpec> {
    let l = match name {
        "NC2" => [[-5.0, 1.0], [0.0, -3.0]],
        "NL2" => [[-4.0, 1.0], [0.4, -6.0]],
        "PR2" => [[-400.0, 20.0], [0.0, -1600.0]],
        _ => return Err("unknown synthetic train case".into()),
    };
    let a = [[-1.0, 0.4], [0.7, -2.0]];
    let q = [0.1, -0.08];
    let nc = name == "NC2";
    let g_fn = |t: f64| [1.0 + 0.2 * (3.0 * t).sin(), 0.7 + 0.1 * (2.0 * t).cos()];
    let gp_fn = |t: f64| [0.6 * (3.0 * t).cos(), -0.2 * (2.0 * t).sin()];
    let gpp_fn = |t: f64| [-1.8 * (3.0 * t).sin(), -0.4 * (2.0 * t).cos()];

    let lp = SparseLinearPart::new(
        2,
        2,
        vec![0, 2, 4],
        vec![0, 1, 0, 1],
        vec![l[0][0], l[1][0], l[0][1], l[1][1]],
    )?;
    let client_pat = ClientPattern::from_rows(2, &[vec![0, 1], vec![0, 1]])?;
    let rhs_n: RhsCallback = Arc::new(move |t, y, o| {
        if nc {
            o.copy_from_slice(&mat2_mv(a, y));
            return Ok(());
        }
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let lg = mat2_mv(l, &gt);
        let e = [y[0] - gt[0], y[1] - gt[1]];
        let ae = mat2_mv(a, &e);
        for i in 0..2 {
            o[i] = gd[i] - lg[i] + ae[i] + q[i] * e[i] * e[i];
        }
        Ok(())
    });
    let jn: JvpCallback = Arc::new(move |t, y, v, o| {
        let av = mat2_mv(a, v);
        let gt = g_fn(t);
        for i in 0..2 {
            o[i] = av[i]
                + if nc {
                    0.0
                } else {
                    2.0 * q[i] * (y[i] - gt[i]) * v[i]
                };
        }
        Ok(())
    });
    let rn = rhs_n.clone();
    let jnn = jn.clone();
    let rhs_full = Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
        rn(t, y, o)?;
        let ly = mat2_mv(l, y);
        o[0] += ly[0];
        o[1] += ly[1];
        Ok(())
    });
    let jvp_full = Arc::new(move |t: f64, y: &[f64], v: &[f64], o: &mut [f64]| {
        jnn(t, y, v, o)?;
        let lv = mat2_mv(l, v);
        o[0] += lv[0];
        o[1] += lv[1];
        Ok(())
    });
    let ft_fn: SplitTimeDerivativeFn = Arc::new(move |t, y, o| {
        if nc {
            o.fill(0.0);
            return Ok(());
        }
        let gt = g_fn(t);
        let gd = gp_fn(t);
        let gdd = gpp_fn(t);
        let lg = mat2_mv(l, &gd);
        let ag = mat2_mv(a, &gd);
        for i in 0..2 {
            o[i] = gdd[i] - lg[i] - ag[i] - 2.0 * q[i] * (y[i] - gt[i]) * gd[i];
        }
        Ok(())
    });
    let imex = ImexSplitProblem::new(name, 2, nc, rhs_n)?.with_nonlinear_jvp(jn);
    let full = OdeProblem::new(
        name,
        2,
        rhs_full,
        None,
        None,
        Some(jvp_full),
        Some(ft_fn.clone()),
        nc,
        None,
        None,
    )?;
    let rr: Value = serde_json::from_str(H2_REFS)?;
    let y0: Vec<f64> = serde_json::from_value(rr["cases"][name]["initial"].clone())?;
    let tf = 0.5;
    let times: Vec<f64> = (0..=10).map(|k| tf * (k as f64) / 10.0).collect();
    Ok(CaseSpec {
        name: name.into(),
        split: "train",
        n: 2,
        tf,
        y0,
        times,
        lp,
        client_pat,
        imex,
        full,
        df_dt: if nc { None } else { Some(ft_fn) },
        fixed_l_supported: true,
        unsupported_reason: None,
    })
}

fn build_case(name: &str) -> R<CaseSpec> {
    if matches!(name, "NC2" | "NL2" | "PR2") {
        return build_synthetic_train(name);
    }
    let m = models::make_model(name, 10_000)?;
    let (split, times) = if name.starts_with("IMEX-") {
        (
            "train",
            (0..=10).map(|k| m.tf * (k as f64) / 10.0).collect(),
        )
    } else {
        (
            "diagnostic",
            models::OFF.iter().map(|&q| q * m.tf).collect(),
        )
    };
    let rows: Vec<Vec<usize>> = (0..m.n).map(|i| m.pat.row(i).to_vec()).collect();
    let client_pat = ClientPattern::from_rows(m.n, &rows)?;
    let df_dt = if m.full.autonomous {
        None
    } else {
        Some(m.ft.clone())
    };
    let unsupported_reason = if name == "H06" {
        Some("time-dependent stiff operator L(t) violates fixed-L contract")
    } else if name == "H10" {
        Some("nonlinear stiff operator G(y) violates fixed-L contract")
    } else {
        None
    };
    Ok(CaseSpec {
        name: name.into(),
        split,
        n: m.n,
        tf: m.tf,
        y0: m.y,
        times,
        lp: m.lp,
        client_pat,
        imex: m.imex,
        full: m.full,
        df_dt,
        fixed_l_supported: m.supported,
        unsupported_reason,
    })
}

/// Disjoint-timing wrapper around [`SparseLuStageClient`] for `DENSE_DEFECT` arms.
///
/// NOTE: `SparseLuStageClient::linearize` invokes `problem.jvp` internally. Callers using
/// `mode == "callbacks"` MUST pass an `OdeProblem` whose `jvp` is UNWRAPPED so `linearize`
/// time is accounted once in `Callback::Prepare` with zero nested double-counting.
struct TimedSparseStageClient {
    inner: SparseLuStageClient,
    timers: Option<Arc<CallbackTimers>>,
    reset_next: Arc<AtomicBool>,
}

impl StageLinearSystem for TimedSparseStageClient {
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
        if self.reset_next.swap(false, Ordering::AcqRel) {
            self.inner.reset_numeric_state();
        }
        if let Some(ct) = &self.timers {
            ct.measure(Callback::Prepare, || {
                self.inner.linearize(problem, t, y, counters)
            })
        } else {
            self.inner.linearize(problem, t, y, counters)
        }
    }

    fn begin_attempt(&mut self, t: f64, y: &[f64], h: f64) -> CoreResult<()> {
        self.inner.begin_attempt(t, y, h)
    }

    fn factor(&mut self, inv_h_gamma: f64, counters: &mut WorkCounters) -> CoreResult<()> {
        if let Some(ct) = &self.timers {
            ct.measure(Callback::Prepare, || {
                self.inner.factor(inv_h_gamma, counters)
            })
        } else {
            self.inner.factor(inv_h_gamma, counters)
        }
    }

    fn solve_in_place(&mut self, b: &mut [f64], counters: &mut WorkCounters) -> CoreResult<()> {
        if let Some(ct) = &self.timers {
            ct.measure(Callback::Solve, || self.inner.solve_in_place(b, counters))
        } else {
            self.inner.solve_in_place(b, counters)
        }
    }
}

#[allow(clippy::large_enum_variant)]
enum ArmEngine {
    DenseDefect {
        runner: Box<DenseDefectRunner>,
        config: DenseDefectConfig,
        reset_next: Arc<AtomicBool>,
    },
    PhiSourceW3 {
        ws: Box<PhiSourceW3Workspace>,
    },
    PhiSourceW2 {
        ws: Box<PhiSourceWorkspace>,
    },
    ResidualLiftW3 {
        ws: ResidualLiftW3Workspace,
        linear: Box<dyn ImexStiffLinear>,
        cfg: ResidualLiftW3Config,
    },
    ImexGeneric {
        ws: ImexRosenbrockWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        imex_cfg: ImexRosenbrockConfig,
    },
    RodasMf {
        linear_cfg: LinearSolverConfig,
    },
}

struct Context {
    engine: ArmEngine,
    problem: ImexSplitProblem,
    full: OdeProblem,
    dd_full: OdeProblem,
    df_dt: Option<SplitTimeDerivativeFn>,
    timers: Option<Arc<CallbackTimers>>,
    arm: String,
    derivative_permission: &'static str,
    equations: &'static str,
    interior_control: &'static str,
    cache_policy: &'static str,
}

fn check_arm_domain_support(case: &CaseSpec, arm: &str) -> Option<String> {
    if !matches!(arm, "dd-seed" | "dd-08" | "dd-off" | "rodas-mf") && !case.fixed_l_supported {
        return Some(
            case.unsupported_reason
                .unwrap_or("fixed-L unsupported")
                .to_string(),
        );
    }
    if matches!(arm, "ps-seed" | "ps-03" | "ps-12")
        && let Err(err) = validate_symmetric_nonpositive_sparse(&case.lp)
    {
        return Some(format!("{err}"));
    }
    None
}

fn build_context(case: &CaseSpec, arm: &str, mode: &str) -> R<Context> {
    let timers = (mode == "callbacks").then(|| Arc::new(CallbackTimers::default()));
    let mut problem = case.imex.clone();
    let mut full = case.full.clone();
    let mut dd_full = case.full.clone();
    let mut df_dt = case.df_dt.clone();

    if let Some(ct) = timers.as_ref() {
        let orig = problem.nonlinear.clone();
        let c1 = ct.clone();
        problem.nonlinear =
            Arc::new(move |t, y, o| c1.measure(Callback::ExplicitRhs, || orig(t, y, o)));
        if let Some(jorig) = problem.nonlinear_jvp.clone() {
            let c2 = ct.clone();
            problem.nonlinear_jvp = Some(Arc::new(move |t, y, v, o| {
                c2.measure(Callback::Jvp, || jorig(t, y, v, o))
            }));
        }
        if let Some(ft_orig) = df_dt.clone() {
            let c3 = ct.clone();
            df_dt = Some(Arc::new(move |t, y, o| {
                c3.measure(Callback::PartialT, || ft_orig(t, y, o))
            }));
        }
        let orig_full = Arc::new(case.full.clone());
        let f_rhs = orig_full.clone();
        let c_rhs = ct.clone();
        let timed_rhs = Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
            c_rhs.measure(Callback::FullRhs, || {
                let mut dc = WorkCounters::default();
                f_rhs.eval_rhs_into(t, y, o, &mut dc)
            })
        });
        let raw_jvp = orig_full.jvp_callback().cloned();
        let timed_jvp = raw_jvp.clone().map(|jorig| {
            let c_jvp = ct.clone();
            Arc::new(move |t: f64, y: &[f64], v: &[f64], o: &mut [f64]| {
                c_jvp.measure(Callback::Jvp, || jorig(t, y, v, o))
            })
                as Arc<dyn Fn(f64, &[f64], &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync>
        });
        let timed_pt = if orig_full.autonomous {
            None
        } else {
            let f_pt = orig_full.clone();
            let c_pt = ct.clone();
            Some(Arc::new(move |t: f64, y: &[f64], o: &mut [f64]| {
                c_pt.measure(Callback::PartialT, || {
                    let mut dc = WorkCounters::default();
                    f_pt.eval_partial_t_into(t, y, o, &mut dc)
                })
            })
                as Arc<
                    dyn Fn(f64, &[f64], &mut [f64]) -> CoreResult<()> + Send + Sync,
                >)
        };
        full = OdeProblem::new(
            &case.name,
            case.n,
            timed_rhs.clone(),
            None,
            None,
            timed_jvp,
            timed_pt.clone(),
            orig_full.autonomous,
            None,
            None,
        )?;
        // For `dd-*`, keep `jvp` unwrapped because `SparseLuStageClient::linearize` calls it
        // inside `Callback::Prepare`, preserving strictly disjoint callback accounting.
        dd_full = OdeProblem::new(
            &case.name,
            case.n,
            timed_rhs,
            None,
            None,
            raw_jvp,
            timed_pt,
            orig_full.autonomous,
            None,
            None,
        )?;
    }

    let (engine, derivative_permission, equations, interior_control, cache_policy) = match arm {
        "dd-seed" | "dd-08" | "dd-off" => {
            let (config, eq, ic) = match arm {
                "dd-seed" => (
                    DenseDefectConfig::seed_midpoint_w(),
                    "full_ode_rodas5p_sparse_lu_requested_dense_w_probe_midpoint",
                    "w_filtered_midpoint_1_2",
                ),
                "dd-08" => (
                    DenseDefectConfig::candidate_08_two_node_w(),
                    "full_ode_rodas5p_sparse_lu_requested_dense_w_probe_1_3_2_3",
                    "w_filtered_two_node_1_3_2_3",
                ),
                "dd-off" => (
                    DenseDefectConfig::ablation_off(),
                    "full_ode_rodas5p_sparse_lu_requested_dense_off",
                    "off",
                ),
                _ => unreachable!(),
            };
            let reset_next = Arc::new(AtomicBool::new(false));
            let sparse =
                SparseLuStageClient::with_path(&case.client_pat, SparseLuPath::FlopThreshold)?;
            let wrapped = Box::new(TimedSparseStageClient {
                inner: sparse,
                timers: timers.clone(),
                reset_next: reset_next.clone(),
            });
            let runner = Box::new(DenseDefectRunner::new(case.n, wrapped)?);
            (
                ArmEngine::DenseDefect {
                    runner,
                    config,
                    reset_next,
                },
                "full_jvp_plus_declared_sparsity_pattern",
                eq,
                ic,
                "sparse_lu_symbolic_retained_numeric_reset_on_reuse",
            )
        }
        "ps-seed" | "ps-03" => {
            let cfg = if arm == "ps-03" {
                PhiSourceW3Config::candidate_03_order2()
            } else {
                PhiSourceW3Config::seed_order1()
            };
            let ws = Box::new(PhiSourceW3Workspace::new(&case.lp, cfg)?);
            (
                ArmEngine::PhiSourceW3 { ws },
                "forbidden",
                if arm == "ps-03" {
                    "fixed_sym_nonpos_L_voc_etd2rk_strong_stiff2_leja_deg8"
                } else {
                    "fixed_sym_nonpos_L_voc_etd1_leja_deg8"
                },
                "off",
                "stack_opitz_leja_h_cache_8slot",
            )
        }
        "ps-12" => {
            let ws = Box::new(PhiSourceWorkspace::new(
                &case.lp,
                PhiSourceConfig::candidate_12_order3(),
            )?);
            (
                ArmEngine::PhiSourceW2 { ws },
                "forbidden",
                "fixed_sym_nonpos_L_voc_etd3rk_strong_stiff3_leja_deg8",
                "off",
                "stack_opitz_leja_h_cache_3slot",
            )
        }
        "rl-seed" | "rl-04" | "rl-02" => {
            let (cfg, perm, eq) = match arm {
                "rl-seed" => (
                    ResidualLiftW3Config::seed(),
                    "forbidden",
                    "split_L_rodas5p_original_stage_0sweeps_seed",
                ),
                "rl-04" => (
                    ResidualLiftW3Config::candidate_04_one_sweep(),
                    "nonlinear_jvp_supplied",
                    "split_L_plus_JN_rodas5p_original_stage_1sweep_omega1",
                ),
                "rl-02" => (
                    ResidualLiftW3Config::control_02_two_sweeps(),
                    "nonlinear_jvp_supplied",
                    "split_L_plus_JN_rodas5p_original_stage_2sweeps_omega1",
                ),
                _ => unreachable!(),
            };
            let mut linear: Box<dyn ImexStiffLinear> = Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?);
            if let Some(ct) = timers.as_ref() {
                linear = Box::new(TimedLinear {
                    inner: linear,
                    timers: ct.clone(),
                });
            }
            (
                ArmEngine::ResidualLiftW3 {
                    ws: ResidualLiftW3Workspace::new(case.n)?,
                    linear,
                    cfg,
                },
                perm,
                eq,
                "off",
                "sparse_direct_shift_factor",
            )
        }
        "ss-seed" => {
            let mut linear: Box<dyn ImexStiffLinear> = Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?);
            if let Some(ct) = timers.as_ref() {
                linear = Box::new(TimedLinear {
                    inner: linear,
                    timers: ct.clone(),
                });
            }
            (
                ArmEngine::ImexGeneric {
                    ws: ImexRosenbrockWorkspace::new(case.n)?,
                    linear,
                    imex_cfg: ImexRosenbrockConfig::default(),
                },
                "forbidden",
                "fixed_L_imex_ark43_sparse_direct_seed",
                "off",
                "sparse_direct_shift_factor",
            )
        }
        "rodas-mf" => {
            let linear_cfg = LinearSolverConfig {
                method: LinearMethod::Gmres,
                preconditioner: PreconditionerKind::None,
                restart: 40,
                maxiter: 400,
                rtol: 1e-8,
                atol: 1e-12,
                ..Default::default()
            };
            (
                ArmEngine::RodasMf { linear_cfg },
                "full_jvp_only",
                "full_ode_rodas5p_matrix_free_g0_baseline",
                "off",
                "none",
            )
        }
        _ => return Err(format!("unknown arm: {arm}").into()),
    };

    Ok(Context {
        engine,
        problem,
        full,
        dd_full,
        df_dt,
        timers,
        arm: arm.into(),
        derivative_permission,
        equations,
        interior_control,
        cache_policy,
    })
}

fn execute_once(
    case: &CaseSpec,
    ctx: &mut Context,
    rtol: f64,
    audit: bool,
    is_reuse_measured: bool,
) -> R<Value> {
    if let Some(t) = &ctx.timers {
        t.reset();
    }
    match &mut ctx.engine {
        ArmEngine::DenseDefect {
            runner, reset_next, ..
        } => {
            runner.reset_stats();
            if is_reuse_measured {
                reset_next.store(true, Ordering::Release);
            }
        }
        ArmEngine::PhiSourceW3 { ws } => ws.reset_stats(),
        ArmEngine::PhiSourceW2 { ws } => ws.reset_stats(),
        _ => {}
    }
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol: 0.01 * rtol,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(case.times.clone())?;

    let ((times, states, meta), integration) =
        measure(Phase::Integration, audit, || match &mut ctx.engine {
            ArmEngine::DenseDefect { runner, config, .. } => {
                let res = runner.integrate_sampled_observed(
                    &ctx.dd_full,
                    (0.0, case.tf),
                    &case.y0,
                    &adaptive,
                    config,
                    &sched,
                )?;
                let meta = json!({
                    "driver": res.driver,
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": res.attempts,
                    "accepted": res.accepted_steps,
                    "rejected": res.rejected_steps,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "extra": res.stats,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
            ArmEngine::PhiSourceW3 { ws } => {
                let res = ws.integrate_sampled_observed(
                    &ctx.problem,
                    (0.0, case.tf),
                    &case.y0,
                    &adaptive,
                    &sched,
                )?;
                let meta = json!({
                    "driver": res.driver,
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": res.attempts,
                    "accepted": res.accepted_steps,
                    "rejected": res.rejected_steps,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "extra": res.stats,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
            ArmEngine::PhiSourceW2 { ws } => {
                let res = ws.integrate_sampled_observed(
                    &ctx.problem,
                    (0.0, case.tf),
                    &case.y0,
                    &adaptive,
                    &sched,
                )?;
                let meta = json!({
                    "driver": res.driver,
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": res.attempts,
                    "accepted": res.accepted_steps,
                    "rejected": res.rejected_steps,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "extra": res.stats,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
            ArmEngine::ResidualLiftW3 { ws, linear, cfg } => {
                let res = ws.integrate_sampled_observed(
                    &ctx.problem,
                    linear.as_mut(),
                    ctx.df_dt.as_ref(),
                    (0.0, case.tf),
                    &case.y0,
                    &adaptive,
                    cfg,
                    &sched,
                )?;
                let meta = json!({
                    "driver": res.driver,
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": res.attempts,
                    "accepted": res.accepted_steps,
                    "rejected": res.rejected_steps,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "extra": res.stats,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
            ArmEngine::ImexGeneric {
                ws,
                linear,
                imex_cfg,
            } => {
                let (res, sampling) = ws.integrate_sampled_dense_observed(
                    &ctx.problem,
                    linear.as_mut(),
                    (0.0, case.tf),
                    &case.y0,
                    &adaptive,
                    &sched,
                    imex_cfg,
                )?;
                let meta = json!({
                    "driver": res.driver,
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": res.attempts,
                    "accepted": res.accepted_steps,
                    "rejected": res.rejected_steps,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "sampling": sampling,
                    "extra": Value::Null,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
            ArmEngine::RodasMf { linear_cfg } => {
                let res = integrate_rodas5p_mf_fast_observed(
                    &ctx.full,
                    (0.0, case.tf),
                    &case.y0,
                    linear_cfg,
                    &adaptive,
                    &sched,
                )?;
                let acc = res.observed.counters.accepted_steps as usize;
                let rej = res.observed.counters.rejected_steps as usize;
                let meta = json!({
                    "driver": "rodas5p-mf-fast-v1",
                    "success": res.observed.success,
                    "message": res.observed.message,
                    "attempts": acc + rej,
                    "accepted": acc,
                    "rejected": rej,
                    "work": res.observed.counters,
                    "output_clipped_steps": res.observed.output_clipped_steps,
                    "extra": Value::Null,
                });
                Ok((res.observed.t, res.observed.y, meta))
            }
        })?;

    let ((out_t, out_y), output_m) = measure(Phase::Output, audit, || Ok((times, states)))?;
    let callbacks = ctx.timers.as_ref().map_or(Value::Null, |t| {
        if ctx.arm == "rodas-mf" {
            t.report(integration.seconds, "rodas")
        } else if matches!(ctx.arm.as_str(), "dd-seed" | "dd-08" | "dd-off") {
            let mut rodas_rep = t.report(integration.seconds, "rodas");
            let imex_rep = t.report(integration.seconds, "imex");
            let prep_val = imex_rep["callbacks"]["prepare_shifted"].clone();
            let solve_val = imex_rep["callbacks"]["solve_shifted"].clone();
            let prep_s = prep_val["seconds"].as_f64().unwrap_or(0.0);
            let solve_s = solve_val["seconds"].as_f64().unwrap_or(0.0);
            // `dd_full` leaves `jvp` unwrapped so `full_jvp` is 0; `full_rhs`, `partial_time_rhs`,
            // `prepare_shifted` (linearize+factor), and `solve_shifted` are strictly disjoint.
            let base_excl = rodas_rep["exclusive_callback_seconds"]
                .as_f64()
                .unwrap_or(0.0);
            let total_excl = base_excl + prep_s + solve_s;
            let residual = integration.seconds - total_excl;
            if let Some(cb_obj) = rodas_rep["callbacks"].as_object_mut() {
                cb_obj.insert("prepare_shifted".into(), prep_val);
                cb_obj.insert("solve_shifted".into(), solve_val);
            }
            rodas_rep["exclusive_callback_seconds"] = json!(total_excl);
            rodas_rep["driver_and_observer_residual_seconds"] = if residual >= 0.0 {
                json!(residual)
            } else {
                Value::Null
            };
            rodas_rep["exclusive_accounting_valid"] = json!(residual >= 0.0);
            rodas_rep
        } else if matches!(ctx.arm.as_str(), "rl-seed" | "rl-04" | "rl-02") {
            let mut imex_rep = t.report(integration.seconds, "imex");
            let rodas_rep = t.report(integration.seconds, "rodas");
            let jvp_val = rodas_rep["callbacks"]["full_jvp"].clone();
            let pt_val = rodas_rep["callbacks"]["partial_time_rhs"].clone();
            let jvp_s = jvp_val["seconds"].as_f64().unwrap_or(0.0);
            let pt_s = pt_val["seconds"].as_f64().unwrap_or(0.0);
            let base_excl = imex_rep["exclusive_callback_seconds"]
                .as_f64()
                .unwrap_or(0.0);
            let total_excl = base_excl + jvp_s + pt_s;
            let residual = integration.seconds - total_excl;
            if let Some(cb_obj) = imex_rep["callbacks"].as_object_mut() {
                cb_obj.insert("full_jvp".into(), jvp_val);
                cb_obj.insert("partial_time_rhs".into(), pt_val);
            }
            imex_rep["exclusive_callback_seconds"] = json!(total_excl);
            imex_rep["driver_and_observer_residual_seconds"] = if residual >= 0.0 {
                json!(residual)
            } else {
                Value::Null
            };
            imex_rep["exclusive_accounting_valid"] = json!(residual >= 0.0);
            imex_rep
        } else {
            t.report(integration.seconds, "imex")
        }
    });
    Ok(json!({
        "actual_output_times": out_t,
        "states": out_y,
        "native": meta,
        "phases": {
            "integration_api": integration.value(),
            "post_output": output_m.value(),
        },
        "callback_audit": callbacks,
    }))
}

pub fn main(audit: bool) -> R<()> {
    for key in [
        "OMP_NUM_THREADS",
        "OPENBLAS_NUM_THREADS",
        "MKL_NUM_THREADS",
        "RAYON_NUM_THREADS",
    ] {
        if std::env::var(key).ok().as_deref() != Some("1") {
            return Err(format!("{key}=1 required").into());
        }
    }
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 7 || args[1] != "run" {
        return Err("usage: rdi_evo_wave03 run <case> <arm> <mode> <lifecycle> <rtol>".into());
    }
    let case_name = &args[2];
    let arm = &args[3];
    let mode = &args[4];
    let lifecycle = &args[5];
    let rtol: f64 = args[6].parse()?;
    if !matches!(mode.as_str(), "plain" | "callbacks" | "allocation") {
        return Err("mode must be plain|callbacks|allocation".into());
    }
    if (mode == "allocation") != audit {
        return Err("allocation mode requires rdi_evo_wave03_alloc binary".into());
    }
    if !matches!(lifecycle.as_str(), "fresh" | "reuse") {
        return Err("lifecycle must be fresh|reuse".into());
    }

    let case = build_case(case_name)?;
    if let Some(reason) = check_arm_domain_support(&case, arm) {
        let doc = json!({
            "schema": "vigilode-evo-wave03-run-v1",
            "status": "unsupported",
            "reason": reason,
            "case": case.name,
            "split": case.split,
            "arm": arm,
            "mode": mode,
            "lifecycle": lifecycle,
            "rtol": rtol,
            "atol": 0.01 * rtol,
            "n": case.n,
            "T": case.tf,
            "allocation_binary": audit,
        });
        println!("{}", serde_json::to_string(&doc)?);
        return Ok(());
    }

    let (mut ctx, setup_m) = measure(Phase::Setup, audit, || build_context(&case, arm, mode))?;
    let prime = if lifecycle == "reuse" {
        Some(execute_once(&case, &mut ctx, rtol, audit, false)?)
    } else {
        None
    };
    let measured = execute_once(&case, &mut ctx, rtol, audit, lifecycle == "reuse")?;
    let int_s = measured["phases"]["integration_api"]["seconds"]
        .as_f64()
        .unwrap_or(0.0);
    let out_s = measured["phases"]["post_output"]["seconds"]
        .as_f64()
        .unwrap_or(0.0);
    let solver_seconds = if lifecycle == "fresh" {
        setup_m.seconds + int_s + out_s
    } else {
        int_s + out_s
    };

    let doc = json!({
        "schema": "vigilode-evo-wave03-run-v1",
        "status": if measured["native"]["success"].as_bool() == Some(true) { "success" } else { "incomplete" },
        "case": case.name,
        "split": case.split,
        "arm": arm,
        "mode": mode,
        "lifecycle": lifecycle,
        "rtol": rtol,
        "atol": 0.01 * rtol,
        "n": case.n,
        "T": case.tf,
        "allocation_binary": audit,
        "same_backend_and_workspace": lifecycle == "reuse",
        "contract_metadata": {
            "equations": ctx.equations,
            "derivative_permission": ctx.derivative_permission,
            "interior_control": ctx.interior_control,
            "cache_policy": ctx.cache_policy,
            "setup_policy": if lifecycle == "fresh" { "included_fresh" } else { "primed_reuse" },
            "output": if case.split == "train" { "11_uniform_requested_samples" } else { "12_rdi_requested_samples" },
            "norm": "requested_time_max_rel_l2_floor_1e-30",
        },
        "phases": {
            "caller_setup": setup_m.value(),
            "solver_seconds": solver_seconds,
        },
        "prime": prime,
        "measured": measured,
    });
    println!("{}", serde_json::to_string(&doc)?);
    Ok(())
}
