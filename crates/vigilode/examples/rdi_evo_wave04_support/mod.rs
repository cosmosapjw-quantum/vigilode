//! Native C8 runner for VIGILODE-EVO-v1.0 wave04 (train + diagnostic splits, fresh & reuse,
//! plain / callbacks / allocation audit modes).
use std::{sync::Arc, time::Instant};

use rodas5p_core::{
    CoreResult, LinearMethod, LinearSolverConfig, PreconditionerKind, WorkCounters,
    sparse_direct::SparseLuPath,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    ImexStiffLinear, OdeProblem, OutputSchedule, SparseDirectImexLinear, SparseLinearPart,
    evo_wave01::SplitTimeDerivativeFn,
    evo_wave02::ShiftedStructureBandLinear,
    evo_wave03::{ResidualLiftW3Config, ResidualLiftW3Workspace},
    integrate_rodas5p_mf_fast_observed,
};
use serde_json::{Value, json};
use vigilode::evo_wave04::{
    CausalChartConfig, CausalChartWorkspace, CheckedPeriodicDeclaration, EVO_W4_CC_11_DRIVER_ID,
    EVO_W4_CC_SEED_DRIVER_ID, EVO_W4_SP_03_DRIVER_ID, EVO_W4_SP_SEED_DRIVER_ID,
    EVO_W4_SS_04_DRIVER_ID, ShiftedStructureCheckedPeriodicLinear, SourceSpatial1dLinear,
    SourceSpatial1dWorkspace, SourceSpatialConfig,
};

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
    periodic_decl: Option<CheckedPeriodicDeclaration>,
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
        periodic_decl: None,
        imex,
        full,
        df_dt: if nc { None } else { Some(ft_fn) },
        fixed_l_supported: true,
        unsupported_reason: None,
    })
}

fn explicit_periodic_decl(name: &str) -> Option<CheckedPeriodicDeclaration> {
    match name {
        // IMEX-5: 1D periodic diffusion (n=512, D=0.05, dx=1/512 -> rate=0.05*512^2=13107.2)
        "IMEX-5" => Some(CheckedPeriodicDeclaration {
            cells: vec![512],
            rates: vec![0.05 / ((1.0 / 512.0) * (1.0 / 512.0))],
        }),
        // H07: 1D periodic diffusion (n=192, a=0.04*192^2)
        "H07" => Some(CheckedPeriodicDeclaration {
            cells: vec![192],
            rates: vec![0.04 * (192.0 * 192.0)],
        }),
        // H08: 2D periodic diffusion (i = x*36 + z -> axis 0 fastest is z=36, axis 1 is x=28)
        "H08" => Some(CheckedPeriodicDeclaration {
            cells: vec![36, 28],
            rates: vec![0.025 * (36.0 * 36.0), 0.025 * (28.0 * 28.0)],
        }),
        _ => None,
    }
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
        periodic_decl: explicit_periodic_decl(name),
        imex: m.imex,
        full: m.full,
        df_dt,
        fixed_l_supported: m.supported,
        unsupported_reason,
    })
}

#[allow(clippy::large_enum_variant)]
enum ArmEngine {
    SourceSpatial1d {
        ws: SourceSpatial1dWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        cfg: SourceSpatialConfig,
        out_states: Vec<Vec<f64>>,
    },
    CausalChart {
        ws: CausalChartWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        cfg: CausalChartConfig,
        out_states: Vec<Vec<f64>>,
    },
    ImexLinear {
        ws: ImexRosenbrockWorkspace,
        linear: Box<dyn ImexStiffLinear>,
        imex_cfg: ImexRosenbrockConfig,
        driver_override: Option<&'static str>,
    },
    ResidualLift {
        ws: ResidualLiftW3Workspace,
        linear: Box<dyn ImexStiffLinear>,
        cfg: ResidualLiftW3Config,
    },
    RodasMf {
        linear_cfg: LinearSolverConfig,
    },
}

struct Context {
    engine: ArmEngine,
    problem: ImexSplitProblem,
    full: OdeProblem,
    df_dt: Option<SplitTimeDerivativeFn>,
    timers: Option<Arc<CallbackTimers>>,
    arm: String,
    derivative_permission: &'static str,
    equations: &'static str,
    interior_control: &'static str,
    cache_policy: &'static str,
    arm_equations: &'static str,
    arm_recipe_id: &'static str,
}

fn check_arm_domain_support(case: &CaseSpec, arm: &str) -> Option<String> {
    if arm != "rodas-mf" && !case.fixed_l_supported {
        return Some(
            case.unsupported_reason
                .unwrap_or("fixed-L unsupported")
                .to_string(),
        );
    }
    match arm {
        "sp-seed" | "sp-03" => {
            if let Err(err) = SourceSpatial1dLinear::from_checked_1d_csc(&case.lp) {
                return Some(format!("{err}"));
            }
        }
        "ss-04" => {
            let Some(decl) = case.periodic_decl.as_ref() else {
                return Some(
                    "CHECKED_PERIODIC_REFUSED: operator lacks constant scalar periodic diffusion declaration"
                        .into(),
                );
            };
            if let Err(err) = ShiftedStructureCheckedPeriodicLinear::new(&case.lp, decl) {
                return Some(format!("{err}"));
            }
        }
        "ss-07" => {
            if let Err(err) = ShiftedStructureBandLinear::from_sparse_tridiagonal(&case.lp) {
                return Some(format!("{err}"));
            }
        }
        _ => {}
    }
    None
}

fn build_context(case: &CaseSpec, arm: &str, mode: &str) -> R<Context> {
    let timers = (mode == "callbacks").then(|| Arc::new(CallbackTimers::default()));
    let mut problem = case.imex.clone();
    let mut full = case.full.clone();
    let mut df_dt = case.df_dt.clone();
    if matches!(
        arm,
        "sp-seed" | "sp-03" | "ss-seed" | "ss-04" | "ss-07" | "cc-seed" | "cc-11"
    ) {
        // Explicitly strip nonlinear_jvp and df_dt on derivative_permission="forbidden" arms
        problem.nonlinear_jvp = None;
        df_dt = None;
    }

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
        let timed_jvp = raw_jvp.map(|jorig| {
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
            timed_rhs,
            None,
            None,
            timed_jvp,
            timed_pt,
            orig_full.autonomous,
            None,
            None,
        )?;
    }

    let wrap_linear = |inner: Box<dyn ImexStiffLinear>| -> Box<dyn ImexStiffLinear> {
        if let Some(ct) = timers.as_ref() {
            Box::new(TimedLinear {
                inner,
                timers: ct.clone(),
            })
        } else {
            inner
        }
    };

    let (
        engine,
        derivative_permission,
        equations,
        interior_control,
        cache_policy,
        arm_equations,
        arm_recipe_id,
    ) = match arm {
        "sp-seed" | "sp-03" => {
            let (cfg, arm_eq, rid) = if arm == "sp-03" {
                (
                    SourceSpatialConfig::candidate_03_1d_affine_phi(),
                    "fixed_L_1d_cartesian_ark43_affine_phi_source_lift",
                    "ccead4ea61adcfb34540f6e23ed8b564a17a4554fb401e80a4e87d951b6c7bfe",
                )
            } else {
                (
                    SourceSpatialConfig::seed_1d_native(),
                    "fixed_L_1d_cartesian_ark43_native_seed",
                    "5adcada2a1866edae973267e3d136ff505a060e91dbc07066a512ea00a60b039",
                )
            };
            let linear = wrap_linear(Box::new(SourceSpatial1dLinear::from_checked_1d_csc(
                &case.lp,
            )?));
            let out_states = (0..case.times.len()).map(|_| vec![0.0; case.n]).collect();
            (
                ArmEngine::SourceSpatial1d {
                    ws: SourceSpatial1dWorkspace::new(case.n)?,
                    linear,
                    cfg,
                    out_states,
                },
                "forbidden",
                "fixed_L_1d_cartesian_split_imex_ark43",
                "off",
                "1d_line_thomas_shift_factor",
                arm_eq,
                rid,
            )
        }
        "ss-seed" | "ss-04" | "ss-07" => {
            let (linear_raw, driver_ov, arm_eq, rid): (
                Box<dyn ImexStiffLinear>,
                Option<&'static str>,
                &'static str,
                &'static str,
            ) = match arm {
                "ss-04" => {
                    let decl = case
                        .periodic_decl
                        .as_ref()
                        .ok_or("missing checked periodic declaration")?;
                    (
                        Box::new(ShiftedStructureCheckedPeriodicLinear::new(&case.lp, decl)?),
                        Some(EVO_W4_SS_04_DRIVER_ID),
                        "fixed_L_imex_ark43_checked_periodic_fft",
                        "5dba194f8c88c0bbe1c4e5d5768b0d48fa5cecb018fb738b620e14fef89dc172",
                    )
                }
                "ss-07" => (
                    Box::new(ShiftedStructureBandLinear::from_sparse_tridiagonal(
                        &case.lp,
                    )?),
                    Some("evo-w2-shifted-band-lowrank-v1"),
                    "fixed_L_imex_ark43_band_lowrank_w2_control",
                    "248a3c00d4a6a02ce92c0287c1cb69ac3a774d548e3291cf585813587cec5462",
                ),
                _ => (
                    Box::new(SparseDirectImexLinear::new(
                        &case.lp,
                        SparseLuPath::FlopThreshold,
                    )?),
                    None,
                    "fixed_L_imex_ark43_sparse_direct_seed",
                    "7b37f0c629f9ccc7a87a5af23c6805075a00451ddf41d2a7fa94ff7a5f2c8f48",
                ),
            };
            (
                ArmEngine::ImexLinear {
                    ws: ImexRosenbrockWorkspace::new(case.n)?,
                    linear: wrap_linear(linear_raw),
                    imex_cfg: ImexRosenbrockConfig::default(),
                    driver_override: driver_ov,
                },
                "forbidden",
                "fixed_L_split_imex_ark43",
                "off",
                "shifted_operator_every_change",
                arm_eq,
                rid,
            )
        }
        "cc-seed" | "cc-11" => {
            let (cfg, arm_eq, rid) = if arm == "cc-11" {
                (
                    CausalChartConfig::candidate_11_retrospective_deg3(),
                    "fixed_L_causal_chart_retrospective_deg3_w1_jet13",
                    "1e18904c00268cf13de212379f1ee9012167471128e58fce77ec7bb9c9eeec08",
                )
            } else {
                (
                    CausalChartConfig::seed_identity_deg3(),
                    "fixed_L_causal_chart_identity_deg3_w1_seed",
                    "07029e2b7276bcac62f6b2679d70ff4dee9635345211f86e0563b8b90545fc36",
                )
            };
            let linear = wrap_linear(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            let out_states = (0..case.times.len()).map(|_| vec![0.0; case.n]).collect();
            (
                ArmEngine::CausalChart {
                    ws: CausalChartWorkspace::new(case.n)?,
                    linear,
                    cfg,
                    out_states,
                },
                "forbidden",
                "fixed_L_split_imex_ark43_causal_chart_deg3_w1",
                "off",
                "sparse_direct_shift_factor",
                arm_eq,
                rid,
            )
        }
        "rl-02" => {
            let linear = wrap_linear(Box::new(SparseDirectImexLinear::new(
                &case.lp,
                SparseLuPath::FlopThreshold,
            )?));
            (
                ArmEngine::ResidualLift {
                    ws: ResidualLiftW3Workspace::new(case.n)?,
                    linear,
                    cfg: ResidualLiftW3Config::control_02_two_sweeps(),
                },
                "nonlinear_jvp_supplied",
                "split_L_plus_JN_rodas5p_original_stage_2sweeps_omega1",
                "off",
                "sparse_direct_shift_factor",
                "split_L_plus_JN_rodas5p_original_stage_2sweeps_omega1",
                "wave01-rl-02-control",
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
                "full_ode_rodas5p_matrix_free_g0_baseline",
                "g0-rodas5p-mf-baseline",
            )
        }
        _ => return Err(format!("unknown arm: {arm}").into()),
    };

    Ok(Context {
        engine,
        problem,
        full,
        df_dt,
        timers,
        arm: arm.into(),
        derivative_permission,
        equations,
        interior_control,
        cache_policy,
        arm_equations,
        arm_recipe_id,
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
    if is_reuse_measured {
        let mut dummy = WorkCounters::default();
        match &mut ctx.engine {
            ArmEngine::SourceSpatial1d { linear, .. }
            | ArmEngine::CausalChart { linear, .. }
            | ArmEngine::ImexLinear { linear, .. }
            | ArmEngine::ResidualLift { linear, .. } => {
                let _ = linear.prepare_shifted(0.0, 0.0, &mut dummy);
            }
            ArmEngine::RodasMf { .. } => {}
        }
        if let Some(t) = &ctx.timers {
            t.reset();
        }
    }
    let adaptive = AdaptiveStepConfig {
        rtol,
        atol: 0.01 * rtol,
        initial_step: 1e-4,
        max_attempts: 10_000,
        ..Default::default()
    };
    let sched = OutputSchedule::new(case.times.clone())?;

    enum IntegrationOutcome {
        SourceSpatial1d {
            driver: &'static str,
            emitted: usize,
            attempts: usize,
            accepted: usize,
            rejected: usize,
            counters: WorkCounters,
            stats: vigilode::evo_wave04::SourceSpatialStats,
        },
        CausalChart {
            driver: &'static str,
            emitted: usize,
            attempts: usize,
            accepted: usize,
            rejected: usize,
            counters: WorkCounters,
            stats: vigilode::evo_wave04::CausalChartStats,
        },
        ImexLinear {
            driver: &'static str,
            res: rodas5p_integrators::imex_rosenbrock::ImexRosenbrockResult,
            sampling: rodas5p_integrators::imex_rosenbrock::ImexDenseSamplingStats,
        },
        ResidualLift {
            res: rodas5p_integrators::evo_wave01::ResidualLiftResult,
        },
        RodasMf {
            res: rodas5p_integrators::Rodas5pMfFastResult,
        },
    }

    let (outcome, integration) = measure(Phase::Integration, audit, || match &mut ctx.engine {
        ArmEngine::SourceSpatial1d {
            ws,
            linear,
            cfg,
            out_states,
        } => {
            let mut counters = WorkCounters::default();
            let (accepted, rejected, attempts, emitted, stats) = ws.integrate_into_preallocated(
                &ctx.problem,
                linear.as_mut(),
                (0.0, case.tf),
                &case.y0,
                &adaptive,
                cfg,
                &case.times,
                out_states,
                &mut counters,
            )?;
            let driver = match cfg.source_lift {
                vigilode::evo_wave04::SourceLiftMode::Native => EVO_W4_SP_SEED_DRIVER_ID,
                vigilode::evo_wave04::SourceLiftMode::AffinePhi => EVO_W4_SP_03_DRIVER_ID,
            };
            Ok(IntegrationOutcome::SourceSpatial1d {
                driver,
                emitted,
                attempts,
                accepted,
                rejected,
                counters,
                stats,
            })
        }
        ArmEngine::CausalChart {
            ws,
            linear,
            cfg,
            out_states,
        } => {
            let mut counters = WorkCounters::default();
            let (accepted, rejected, attempts, emitted, stats) = ws.integrate_into_preallocated(
                &ctx.problem,
                linear.as_mut(),
                (0.0, case.tf),
                &case.y0,
                &adaptive,
                cfg,
                &case.times,
                out_states,
                &mut counters,
            )?;
            let driver = match cfg.chart {
                vigilode::evo_wave04::CausalChartMode::Identity => EVO_W4_CC_SEED_DRIVER_ID,
                vigilode::evo_wave04::CausalChartMode::Retrospective => EVO_W4_CC_11_DRIVER_ID,
            };
            Ok(IntegrationOutcome::CausalChart {
                driver,
                emitted,
                attempts,
                accepted,
                rejected,
                counters,
                stats,
            })
        }
        ArmEngine::ImexLinear {
            ws,
            linear,
            imex_cfg,
            driver_override,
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
            let driver = driver_override.unwrap_or(res.driver);
            Ok(IntegrationOutcome::ImexLinear {
                driver,
                res,
                sampling,
            })
        }
        ArmEngine::ResidualLift { ws, linear, cfg } => {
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
            Ok(IntegrationOutcome::ResidualLift { res })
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
            Ok(IntegrationOutcome::RodasMf { res })
        }
    })?;

    // Build JSON metadata outside Phase::Integration so integration allocation audit stays strictly clean!
    let (times, states, meta) = match outcome {
        IntegrationOutcome::SourceSpatial1d {
            driver,
            emitted,
            attempts,
            accepted,
            rejected,
            counters,
            stats,
        } => {
            let success = emitted == case.times.len();
            let meta = json!({
                "driver": driver,
                "success": success,
                "message": if success { "ok" } else { "incomplete" },
                "attempts": attempts,
                "accepted": accepted,
                "rejected": rejected,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (emitted, Vec::new(), meta)
        }
        IntegrationOutcome::CausalChart {
            driver,
            emitted,
            attempts,
            accepted,
            rejected,
            counters,
            stats,
        } => {
            let success = emitted == case.times.len();
            let meta = json!({
                "driver": driver,
                "success": success,
                "message": if success { "ok" } else { "incomplete" },
                "attempts": attempts,
                "accepted": accepted,
                "rejected": rejected,
                "work": counters,
                "output_clipped_steps": 0,
                "extra": stats,
            });
            (emitted, Vec::new(), meta)
        }
        IntegrationOutcome::ImexLinear {
            driver,
            res,
            sampling,
        } => {
            let meta = json!({
                "driver": driver,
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
            (res.observed.t.len(), res.observed.y, meta)
        }
        IntegrationOutcome::ResidualLift { res } => {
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
            (res.observed.t.len(), res.observed.y, meta)
        }
        IntegrationOutcome::RodasMf { res } => {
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
            (res.observed.t.len(), res.observed.y, meta)
        }
    };

    // Extract outputs in Phase::Output (separate from hot-loop Integration!)
    let ((out_t, out_y), output_m) = measure(Phase::Output, audit, || {
        let emitted = times;
        let t_vec = case.times[..emitted].to_vec();
        let y_vec = match &ctx.engine {
            ArmEngine::SourceSpatial1d { out_states, .. }
            | ArmEngine::CausalChart { out_states, .. } => out_states[..emitted].to_vec(),
            _ => states,
        };
        Ok((t_vec, y_vec))
    })?;

    let callbacks = ctx.timers.as_ref().map_or(Value::Null, |t| {
        if ctx.arm == "rodas-mf" {
            t.report(integration.seconds, "rodas")
        } else if ctx.arm == "rl-02" {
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
        return Err("usage: rdi_evo_wave04 run <case> <arm> <mode> <lifecycle> <rtol>".into());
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
        return Err("allocation mode requires rdi_evo_wave04_alloc binary".into());
    }
    if !matches!(lifecycle.as_str(), "fresh" | "reuse") {
        return Err("lifecycle must be fresh|reuse".into());
    }

    let case = build_case(case_name)?;
    if let Some(reason) = check_arm_domain_support(&case, arm) {
        let doc = json!({
            "schema": "vigilode-evo-wave04-run-v1",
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
        "schema": "vigilode-evo-wave04-run-v1",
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
        "arm_implementation_metadata": {
            "arm": ctx.arm,
            "arm_equations": ctx.arm_equations,
            "recipe_id": ctx.arm_recipe_id,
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
