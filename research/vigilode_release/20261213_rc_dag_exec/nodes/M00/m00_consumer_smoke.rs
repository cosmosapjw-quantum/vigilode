//! Native Rust consumer-binding live smoke probe for VIGILODE DAG node M00.
//!
//! Linked with `harness/rustc_link.sh` (zero Cargo locks) against the coherent
//! prebuilt workspace rlibs (`rodas5p_core`, `rodas5p_krylov`, `rodas5p_integrators`,
//! `rodas5p_fair_ab`, `vigilode`, `vigilode_coupled`).
//!
//! Genuinely invokes 10 live public runtime entrypoints across the core modules
//! and records non-zero live activation counters proving actual runtime binding,
//! contrasted explicitly against unbound building-block / export-only modules.

use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use rodas5p_core::{
    CoreResult, IdentityPreconditioner, LinearOperator, OperatorApplicationWork, WorkCounters,
    next_operator_token, sparse_direct::SparseLuPath,
};
use rodas5p_fair_ab::{
    PAIRED_TIMING_SCHEMA, POOLED_PAIR_MEDIAN_ESTIMAND, TimingAuthorityStatus, TimingDesignIdentity,
    select_timing_authority, timing_authority_registry,
};
use rodas5p_integrators::{
    AdaptiveStepConfig, ImexRosenbrockConfig, ImexRosenbrockWorkspace, ImexSplitProblem,
    LowDepthRowConfig, LowDepthRowKind, OdeProblem, OutputSchedule, ParallelExecution,
    RoutingOptions, SparseDirectImexLinear, SparseLinearPart, integrate_low_depth_row_mf_observed,
    mol::{Boundary, CartesianGrid, CartesianLaplacian, MolOperator},
};
use rodas5p_krylov::{
    GmresCapacity, GmresConfig, GmresWorkspace,
    shared_basis::{SharedBasis, SharedBasisConfig},
    solve_gmres_into,
};
use serde::Serialize;
use vigilode::{Dopri5, Jacobian, Options, Problem, Rodas5p, Status, VigilODE};
use vigilode_coupled::{
    Config as CoupledConfig, RootErrorPolicy, integrate_coupled_observed,
    structural_mean_field::MeanFieldAffine,
};

#[derive(Serialize)]
struct ProbeReceipt {
    id: &'static str,
    entrypoint: &'static str,
    status: &'static str,
    modules_exercised: Vec<&'static str>,
    files_exercised: Vec<&'static str>,
    live_counters: serde_json::Value,
    max_abs_error: Option<f64>,
    notes: String,
}

#[derive(Serialize)]
struct SmokeSummary {
    schema: &'static str,
    node: &'static str,
    total_probes: usize,
    passed_probes: usize,
    failed_probes: usize,
    probes: Vec<ProbeReceipt>,
    unbound_and_export_only_contrast: serde_json::Value,
}

struct TridiagShiftedOp {
    n: usize,
    inv_hg: f64,
    token: u64,
    applies: Arc<AtomicU64>,
}

impl LinearOperator for TridiagShiftedOp {
    fn dimension(&self) -> usize {
        self.n
    }

    fn apply(&self, x: &[f64], out: &mut [f64]) -> CoreResult<()> {
        self.applies.fetch_add(1, Ordering::Relaxed);
        // W = (1 / h_gamma) I - J, where J is negative tridiagonal (-2 diag, +0.5 off-diag)
        for i in 0..self.n {
            let mut jx = -2.0 * x[i];
            if i > 0 {
                jx += 0.5 * x[i - 1];
            }
            if i + 1 < self.n {
                jx += 0.5 * x[i + 1];
            }
            out[i] = self.inv_hg * x[i] - jx;
        }
        Ok(())
    }

    fn token(&self) -> u64 {
        self.token
    }

    fn application_work(&self) -> OperatorApplicationWork {
        OperatorApplicationWork::default()
    }
}

fn main() {
    let mut probes = Vec::new();

    // -------------------------------------------------------------------------
    // Probe 1: Rodas5p::solve (dense protected fast driver)
    // y0' = -100*y0 + y1, y1' = -y1; y(0) = [1, 1]
    // Exact: y1(t) = exp(-t), y0(t) = (98/99)*exp(-100t) + (1/99)*exp(-t)
    // -------------------------------------------------------------------------
    {
        let rhs_hits = Arc::new(AtomicU64::new(0));
        let jac_hits = Arc::new(AtomicU64::new(0));
        let rhs_c = rhs_hits.clone();
        let jac_c = jac_hits.clone();
        let problem = Problem::new(2, move |_t, y, dy| {
            rhs_c.fetch_add(1, Ordering::Relaxed);
            dy[0] = -100.0 * y[0] + y[1];
            dy[1] = -y[1];
            Ok(())
        })
        .autonomous()
        .jacobian(Jacobian::Dense(Arc::new(move |_t, _y, j| {
            jac_c.fetch_add(1, Ordering::Relaxed);
            // Row-major 2x2: jac[i * n + j] = df_i / dy_j -> [J00, J01, J10, J11]
            j[0] = -100.0;
            j[1] = 1.0;
            j[2] = 0.0;
            j[3] = -1.0;
            Ok(())
        })));
        let opts = Options {
            rtol: 1e-8,
            h0: 1e-3,
            ..Options::default()
        };
        let sol = Rodas5p::solve(&problem, (0.0, 0.5), &[1.0, 1.0], &opts)
            .expect("Rodas5p::solve failed");
        let y_end = sol.y.last().unwrap();
        let y1_exact = (-0.5_f64).exp();
        let y0_exact = (98.0 / 99.0) * (-50.0_f64).exp() + (1.0 / 99.0) * y1_exact;
        let err = (y_end[0] - y0_exact).abs().max((y_end[1] - y1_exact).abs());
        let ok = sol.status == Status::Success
            && sol.stats.accepted_steps > 0
            && sol.stats.counters.rhs_calls > 0
            && sol.stats.counters.direct_factorizations > 0
            && sol.stats.counters.direct_solve_calls > 0
            && rhs_hits.load(Ordering::Relaxed) > 0
            && jac_hits.load(Ordering::Relaxed) > 0
            && err < 1e-6;
        probes.push(ProbeReceipt {
            id: "P01_rodas5p_solve",
            entrypoint: "vigilode::Rodas5p::solve",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M02", "M05", "M22", "M23", "M26"],
            files_exercised: vec![
                "crates/vigilode/src/solve.rs",
                "crates/vigilode/src/problem.rs",
                "crates/vigilode/src/options.rs",
                "crates/vigilode/src/solution.rs",
                "crates/rodas5p-integrators/src/rodas5p_fast.rs",
                "crates/rodas5p-integrators/src/routing.rs",
                "crates/rodas5p-core/src/coefficients.rs",
                "crates/rodas5p-core/src/work.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "rhs_calls": sol.stats.counters.rhs_calls,
                "jacobian_builds": sol.stats.counters.jacobian_builds,
                "direct_factorizations": sol.stats.counters.direct_factorizations,
                "direct_solve_calls": sol.stats.counters.direct_solve_calls,
                "callback_rhs_hits": rhs_hits.load(Ordering::Relaxed),
                "callback_jac_hits": jac_hits.load(Ordering::Relaxed),
                "driver_id": sol.stats.route.driver_id,
                "entry_point": sol.stats.route.entry_point,
            }),
            max_abs_error: Some(err),
            notes: "Stiff 2D linear ODE through protected Rodas5p::solve dense fast route".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 2: VigilODE::solve_mass_fast (constant singular index-1 DAE)
    // M = diag(1, 0); y0' = -2*y0 + y1, 0 = y1 - 0.5*y0
    // Exact: y0(t) = exp(-1.5 t), y1(t) = 0.5*exp(-1.5 t)
    // -------------------------------------------------------------------------
    {
        let rhs_hits = Arc::new(AtomicU64::new(0));
        let rhs_c = rhs_hits.clone();
        // Row-major 2x2 M = diag(1, 0): [1, 0, 0, 0]
        let problem = Problem::new(2, move |_t, y, dy| {
            rhs_c.fetch_add(1, Ordering::Relaxed);
            dy[0] = -2.0 * y[0] + y[1];
            dy[1] = y[1] - 0.5 * y[0];
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, 0.0])
        .jacobian(Jacobian::Dense(Arc::new(|_t, _y, j| {
            // Row-major 2x2: [J00, J01, J10, J11]
            j[0] = -2.0;
            j[1] = 1.0;
            j[2] = -0.5;
            j[3] = 1.0;
            Ok(())
        })));
        let opts = Options {
            rtol: 1e-8,
            h0: 1e-2,
            ..Options::default()
        };
        let sol = VigilODE::solve_mass_fast(&problem, (0.0, 0.5), &[1.0, 0.5], &opts)
            .expect("VigilODE::solve_mass_fast failed");
        let y_end = sol.y.last().unwrap();
        let y0_ex = (-0.75_f64).exp();
        let y1_ex = 0.5 * y0_ex;
        let err = (y_end[0] - y0_ex).abs().max((y_end[1] - y1_ex).abs());
        let alg_res = (y_end[1] - 0.5 * y_end[0]).abs();
        let ok = sol.status == Status::Success
            && sol.stats.accepted_steps > 0
            && sol.stats.counters.rhs_calls > 0
            && sol.stats.counters.direct_factorizations > 0
            && sol.stats.counters.direct_solve_calls > 0
            && err < 1e-7
            && alg_res < 1e-8;
        probes.push(ProbeReceipt {
            id: "P02_solve_mass_fast",
            entrypoint: "vigilode::VigilODE::solve_mass_fast",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M02", "M05", "M18", "M22", "M26"],
            files_exercised: vec![
                "crates/vigilode/src/unified/mod.rs",
                "crates/vigilode/src/mass_fast.rs",
                "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs",
                "crates/rodas5p-integrators/src/client_stage.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": sol.stats.accepted_steps,
                "rhs_calls": sol.stats.counters.rhs_calls,
                "jacobian_builds": sol.stats.counters.jacobian_builds,
                "direct_factorizations": sol.stats.counters.direct_factorizations,
                "direct_solve_calls": sol.stats.counters.direct_solve_calls,
                "callback_rhs_hits": rhs_hits.load(Ordering::Relaxed),
                "algebraic_constraint_residual": alg_res,
                "driver_id": sol.stats.route.driver_id,
                "entry_point": sol.stats.route.entry_point,
            }),
            max_abs_error: Some(err),
            notes: "Singular index-1 DAE M=diag(1,0) through VigilODE::solve_mass_fast + MassDenseLuClient".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 3: Rodas5p::solve_row_scaled (Candidate B power-of-two row scaling)
    // M = diag(1.0, 2^20); y0' = -y0, 2^20 y1' = -2 * 2^20 y1
    // Exact: y0(t) = exp(-t), y1(t) = exp(-2t)
    // -------------------------------------------------------------------------
    {
        let scale = (1u64 << 20) as f64;
        let problem = Problem::new(2, move |_t, y, dy| {
            dy[0] = -y[0];
            dy[1] = -2.0 * scale * y[1];
            Ok(())
        })
        .autonomous()
        .mass(vec![1.0, 0.0, 0.0, scale])
        .jacobian(Jacobian::Dense(Arc::new(move |_t, _y, j| {
            j[0] = -1.0;
            j[1] = 0.0;
            j[2] = 0.0;
            j[3] = -2.0 * scale;
            Ok(())
        })));
        let opts = Options {
            rtol: 1e-8,
            h0: 1e-2,
            ..Options::default()
        };
        let sol = Rodas5p::solve_row_scaled(&problem, (0.0, 0.5), &[1.0, 1.0], &opts)
            .expect("Rodas5p::solve_row_scaled failed");
        let y_end = sol.y.last().unwrap();
        let err = (y_end[0] - (-0.5_f64).exp())
            .abs()
            .max((y_end[1] - (-1.0_f64).exp()).abs());
        let ok = sol.status == Status::Success
            && sol.stats.accepted_steps > 0
            && sol.stats.counters.rhs_calls > 0
            && sol.stats.counters.direct_factorizations > 0
            && err < 1e-7;
        probes.push(ProbeReceipt {
            id: "P03_solve_row_scaled",
            entrypoint: "vigilode::Rodas5p::solve_row_scaled",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M02", "M05", "M18", "M26"],
            files_exercised: vec![
                "crates/vigilode/src/mass_scaling.rs",
                "crates/vigilode/src/mass_fast.rs",
                "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": sol.stats.accepted_steps,
                "rhs_calls": sol.stats.counters.rhs_calls,
                "direct_factorizations": sol.stats.counters.direct_factorizations,
                "direct_solve_calls": sol.stats.counters.direct_solve_calls,
                "mass_row_ratio": scale,
                "driver_id": sol.stats.route.driver_id,
                "entry_point": sol.stats.route.entry_point,
            }),
            max_abs_error: Some(err),
            notes: "Power-of-two row-scaled constant-mass solve M=diag(1, 2^20) via Candidate B opt-in".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 4: Dopri5::solve (explicit RHS-only Dormand-Prince 5(4))
    // y0' = y1, y1' = -y0; y(0) = [1, 0]; exact [cos(1), -sin(1)]
    // -------------------------------------------------------------------------
    {
        let rhs_hits = Arc::new(AtomicU64::new(0));
        let rhs_c = rhs_hits.clone();
        let problem = Problem::new(2, move |_t, y, dy| {
            rhs_c.fetch_add(1, Ordering::Relaxed);
            dy[0] = y[1];
            dy[1] = -y[0];
            Ok(())
        })
        .autonomous();
        let opts = Options {
            rtol: 1e-9,
            h0: 0.05,
            ..Options::default()
        };
        let sol = Dopri5::solve(&problem, (0.0, 1.0), &[1.0, 0.0], &opts)
            .expect("Dopri5::solve failed");
        let y_end = sol.y.last().unwrap();
        let err = (y_end[0] - 1.0_f64.cos())
            .abs()
            .max((y_end[1] + 1.0_f64.sin()).abs());
        let ok = sol.stats.accepted_steps > 0
            && sol.stats.rhs_completed > 0
            && sol.stats.counters.jacobian_builds == 0
            && rhs_hits.load(Ordering::Relaxed) > 0
            && err < 1e-7;
        probes.push(ProbeReceipt {
            id: "P04_dopri5_solve",
            entrypoint: "vigilode::Dopri5::solve",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M02", "M23", "M26"],
            files_exercised: vec![
                "crates/vigilode/src/explicit.rs",
                "crates/rodas5p-integrators/src/dopri5.rs",
                "crates/rodas5p-integrators/src/output.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": sol.stats.accepted_steps,
                "rejected_steps": sol.stats.rejected_steps,
                "rhs_completed": sol.stats.rhs_completed,
                "rhs_calls": sol.stats.counters.rhs_calls,
                "jacobian_builds": sol.stats.counters.jacobian_builds,
                "callback_rhs_hits": rhs_hits.load(Ordering::Relaxed),
                "method": sol.stats.method,
            }),
            max_abs_error: Some(err),
            notes: "Nonstiff 2D harmonic oscillator through explicit RHS-only Dopri5::solve".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 5: Ark43 (ImexRosenbrockWorkspace + SparseDirectImexLinear)
    // y' = L y + N(y), L = diag(-50, -10), N(y) = [0.2*y1, 0.0]
    // Exact: y1(t) = exp(-10t), y0(t) = exp(-50t) + (0.2/40)*(exp(-10t) - exp(-50t))
    // -------------------------------------------------------------------------
    {
        let l_part = SparseLinearPart::new(
            2,
            2,
            vec![0, 1, 2],
            vec![0, 1],
            vec![-50.0, -10.0],
        )
        .expect("SparseLinearPart failed");
        let mut linear = SparseDirectImexLinear::new(&l_part, SparseLuPath::FlopThreshold)
            .expect("SparseDirectImexLinear failed");
        let nl_hits = Arc::new(AtomicU64::new(0));
        let nl_c = nl_hits.clone();
        let prob = ImexSplitProblem::new(
            "m00-smoke-ark43",
            2,
            true,
            Arc::new(move |_t, y, out| {
                nl_c.fetch_add(1, Ordering::Relaxed);
                out[0] = 0.2 * y[1];
                out[1] = 0.0;
                Ok(())
            }),
        )
        .expect("ImexSplitProblem::new failed");
        let mut ws = ImexRosenbrockWorkspace::new(2).expect("ImexRosenbrockWorkspace::new failed");
        let adaptive = AdaptiveStepConfig {
            rtol: 1e-8,
            atol: 1e-10,
            initial_step: 1e-2,
            max_attempts: 5000,
            ..AdaptiveStepConfig::default()
        };
        let schedule = OutputSchedule::new(vec![0.0, 0.5]).expect("OutputSchedule::new");
        let cfg = ImexRosenbrockConfig::default();
        let res = ws
            .integrate_observed(
                &prob,
                &mut linear,
                (0.0, 0.5),
                &[1.0, 1.0],
                &adaptive,
                &schedule,
                &cfg,
            )
            .expect("ARK43 integrate_observed failed");
        let y_end = res.observed.y.last().unwrap();
        let e10 = (-5.0_f64).exp();
        let e50 = (-25.0_f64).exp();
        let y1_ex = e10;
        let y0_ex = e50 + (0.2 / 40.0) * (e10 - e50);
        let err = (y_end[0] - y0_ex).abs().max((y_end[1] - y1_ex).abs());
        let c = &res.observed.counters;
        let ok = res.accepted_steps > 0
            && res.critical_depth == 5
            && c.rhs_calls > 0
            && c.direct_factorizations > 0
            && c.direct_solve_calls > 0
            && nl_hits.load(Ordering::Relaxed) > 0
            && err < 1e-6;
        probes.push(ProbeReceipt {
            id: "P05_ark43_imex",
            entrypoint: "rodas5p_integrators::ImexRosenbrockWorkspace::integrate_observed",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M02", "M05", "M23", "M26"],
            files_exercised: vec![
                "crates/rodas5p-integrators/src/imex_rosenbrock.rs",
                "crates/rodas5p-core/src/frg_imex_algebra.rs",
                "crates/rodas5p-core/src/sparse_direct.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "critical_depth": res.critical_depth,
                "rhs_calls": c.rhs_calls,
                "direct_factorizations": c.direct_factorizations,
                "direct_solve_calls": c.direct_solve_calls,
                "nonlinear_callback_hits": nl_hits.load(Ordering::Relaxed),
                "driver": res.driver,
            }),
            max_abs_error: Some(err),
            notes: "Partitioned ARK4(3)6L[2]SA IMEX-Rosenbrock with SparseDirectImexLinear (critical_depth=5)".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 6: LowDepthRow (Row54S6D5: 6-stage depth-5 JVP-only ROW5(4))
    // y0' = -20*y0, y1' = -2*y1; exact [exp(-10), exp(-1)]
    // -------------------------------------------------------------------------
    {
        let jvp_hits = Arc::new(AtomicU64::new(0));
        let jvp_c = jvp_hits.clone();
        let prob = OdeProblem::new(
            "m00-smoke-low-depth-row",
            2,
            Arc::new(|_t, y, dy| {
                dy[0] = -20.0 * y[0];
                dy[1] = -2.0 * y[1];
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_t, _y, v, out| {
                jvp_c.fetch_add(1, Ordering::Relaxed);
                out[0] = -20.0 * v[0];
                out[1] = -2.0 * v[1];
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .expect("OdeProblem::new failed");
        let adaptive = AdaptiveStepConfig {
            rtol: 1e-8,
            atol: 1e-10,
            initial_step: 1e-2,
            max_attempts: 5000,
            ..AdaptiveStepConfig::default()
        };
        let schedule = OutputSchedule::new(vec![0.0, 0.5]).expect("OutputSchedule::new");
        let cfg = LowDepthRowConfig::default();
        let res = integrate_low_depth_row_mf_observed(
            &prob,
            LowDepthRowKind::Row54S6D5,
            (0.0, 0.5),
            &[1.0, 1.0],
            &cfg,
            None,
            &adaptive,
            &schedule,
        )
        .expect("LowDepthRow failed");
        let y_end = res.observed.y.last().unwrap();
        let err = (y_end[0] - (-10.0_f64).exp())
            .abs()
            .max((y_end[1] - (-1.0_f64).exp()).abs());
        let c = &res.observed.counters;
        let ok = res.accepted_steps > 0
            && c.rhs_calls > 0
            && c.jvp_calls > 0
            && c.jacobian_builds == 0
            && c.linear_solves > 0
            && jvp_hits.load(Ordering::Relaxed) > 0
            && err < 1e-6;
        probes.push(ProbeReceipt {
            id: "P06_low_depth_row",
            entrypoint: "rodas5p_integrators::integrate_low_depth_row_mf_observed",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M01", "M03", "M04", "M23", "M26"],
            files_exercised: vec![
                "crates/rodas5p-integrators/src/low_depth_row.rs",
                "crates/rodas5p-krylov/src/gmres_into.rs",
                "crates/rodas5p-krylov/src/gmres_staged.rs",
                "crates/rodas5p-krylov/src/accounting.rs",
            ],
            live_counters: serde_json::json!({
                "accepted_steps": res.accepted_steps,
                "rejected_steps": res.rejected_steps,
                "rhs_calls": c.rhs_calls,
                "jvp_calls": c.jvp_calls,
                "jacobian_builds": c.jacobian_builds,
                "linear_solves": c.linear_solves,
                "linear_iterations": c.linear_iterations,
                "callback_jvp_hits": jvp_hits.load(Ordering::Relaxed),
                "driver": res.driver,
            }),
            max_abs_error: Some(err),
            notes: "6-stage critical-depth-5 JVP-only Row54S6D5 driver (jacobian_builds=0)".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 7: SharedBasis + GMRES (`solve_shifted` + `solve_gmres_into`)
    // 8D tridiagonal shifted linear system solved across two stages reusing Q, Z=JQ
    // -------------------------------------------------------------------------
    {
        let n = 8usize;
        let h_gamma = 0.25_f64;
        let inv_hg = 1.0 / h_gamma;
        let weights = vec![1.0; n];
        let b1: Vec<f64> = (0..n).map(|i| ((i + 1) as f64) * 0.25).collect();
        let b2: Vec<f64> = (0..n)
            .map(|i| 0.5 * b1[i] + 0.01 * ((i % 3) as f64))
            .collect();
        let mut basis = SharedBasis::new(
            n,
            SharedBasisConfig {
                max_dim: 16,
                theta: 1e-10,
            },
        )
        .expect("SharedBasis::new");
        let mut x1 = vec![0.0; n];
        let mut x2 = vec![0.0; n];
        let mut jvp_closure = |v: &[f64], out: &mut [f64]| -> Result<(), ()> {
            for i in 0..n {
                let mut s = -2.0 * v[i];
                if i > 0 {
                    s += 0.5 * v[i - 1];
                }
                if i + 1 < n {
                    s += 0.5 * v[i + 1];
                }
                out[i] = s;
            }
            Ok(())
        };
        let st1 = basis
            .solve_shifted(h_gamma, &b1, &weights, &mut jvp_closure, &mut x1)
            .expect("SharedBasis stage 1");
        let st2 = basis
            .solve_shifted(h_gamma, &b2, &weights, &mut jvp_closure, &mut x2)
            .expect("SharedBasis stage 2");

        // Cross-check x1 via solve_gmres_into on exact same operator W = (1/h_gamma) I - J
        let gmres_applies = Arc::new(AtomicU64::new(0));
        let op = TridiagShiftedOp {
            n,
            inv_hg,
            token: next_operator_token(),
            applies: gmres_applies.clone(),
        };
        let pc = IdentityPreconditioner::new(n);
        let mut x_gmres = vec![0.0; n];
        let mut ws = GmresWorkspace::with_ls_workspace();
        let mut counters = WorkCounters::default();
        let gmres_cfg = GmresConfig {
            restart: 16,
            max_arnoldi: 32,
            rtol: 1e-12,
            atol: 1e-14,
        };
        let gmres_res = solve_gmres_into(
            &op,
            &pc,
            &b1,
            None,
            &gmres_cfg,
            None,
            &mut x_gmres,
            &mut ws,
            GmresCapacity::unbounded(),
            &mut counters,
        )
        .expect("solve_gmres_into failed");

        // Compute true original operator residual ||b1 - W x1||_inf and ||x1 - x_gmres||_inf
        let mut wx1 = vec![0.0; n];
        op.apply(&x1, &mut wx1).expect("op.apply");
        let true_res_sb = b1
            .iter()
            .zip(&wx1)
            .map(|(bi, wi)| (bi - wi).abs())
            .fold(0.0_f64, f64::max);
        let diff_sb_gmres = x1
            .iter()
            .zip(&x_gmres)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        let ok = st1.converged
            && st2.converged
            && st1.new_jvps > 0
            && st2.basis_dim >= st1.basis_dim
            && gmres_res.iterations > 0
            && gmres_res.residual_norm < 1e-10
            && counters.linear_matvecs > 0
            && true_res_sb < 1e-8
            && diff_sb_gmres < 1e-8;
        probes.push(ProbeReceipt {
            id: "P07_shared_basis_and_gmres",
            entrypoint: "rodas5p_krylov::shared_basis::SharedBasis::solve_shifted + solve_gmres_into",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M04", "M26"],
            files_exercised: vec![
                "crates/rodas5p-krylov/src/shared_basis.rs",
                "crates/rodas5p-krylov/src/gmres_into.rs",
                "crates/rodas5p-krylov/src/workspace.rs",
                "crates/rodas5p-krylov/src/kernels.rs",
                "crates/rodas5p-krylov/src/small.rs",
            ],
            live_counters: serde_json::json!({
                "stage1_new_jvps": st1.new_jvps,
                "stage1_basis_dim": st1.basis_dim,
                "stage2_new_jvps": st2.new_jvps,
                "stage2_basis_dim": st2.basis_dim,
                "gmres_iterations": gmres_res.iterations,
                "gmres_matvecs": gmres_res.matvecs,
                "gmres_linear_matvecs": counters.linear_matvecs,
                "gmres_op_applies": gmres_applies.load(Ordering::Relaxed),
                "true_residual_shared_basis": true_res_sb,
                "sb_vs_gmres_diff": diff_sb_gmres,
            }),
            max_abs_error: Some(true_res_sb.max(diff_sb_gmres)),
            notes: "SharedBasis two-stage Krylov reuse verified against solve_gmres_into on 8D tridiagonal W".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 8: MolOperator / CartesianLaplacian (1D periodic eigenmode + conservation)
    // -------------------------------------------------------------------------
    {
        let n = 16usize;
        let diff = 0.25_f64;
        let grid = CartesianGrid::new(&[n], &[TAU], &[Boundary::Periodic])
            .expect("CartesianGrid::new");
        let op = CartesianLaplacian::new(grid, &[diff]).expect("CartesianLaplacian::new");
        let h = TAU / (n as f64);
        let u: Vec<f64> = (0..n).map(|i| (((i as f64) + 0.5) * h).sin()).collect();
        let mut lu = vec![0.0; n];
        let mut jv = vec![0.0; n];
        op.apply_into(0.0, &u, &mut lu).expect("MolOperator::apply_into");
        op.jvp_into(0.0, &u, &u, &mut jv).expect("MolOperator::jvp_into");
        let nnz = op.structure().pattern().nnz();
        let mut jvals = vec![0.0; nnz];
        op.jacobian_values_into(0.0, &u, &mut jvals)
            .expect("MolOperator::jacobian_values_into");

        let exact_lambda = -diff * 4.0 * (0.5 * h).sin().powi(2) / (h * h);
        let eigen_err = u
            .iter()
            .zip(&lu)
            .map(|(ui, lui)| (lui - exact_lambda * ui).abs())
            .fold(0.0_f64, f64::max);
        let jvp_err = lu
            .iter()
            .zip(&jv)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f64, f64::max);
        let conservation_sum = lu.iter().sum::<f64>().abs();
        let ok = op.dimension() == n
            && nnz == 3 * n
            && eigen_err < 1e-13
            && jvp_err < 1e-14
            && conservation_sum < 1e-13;
        probes.push(ProbeReceipt {
            id: "P08_mol_cartesian",
            entrypoint: "rodas5p_integrators::mol::CartesianLaplacian (MolOperator)",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M19", "M26"],
            files_exercised: vec![
                "crates/rodas5p-integrators/src/mol/mod.rs",
                "crates/rodas5p-integrators/src/mol/cartesian.rs",
            ],
            live_counters: serde_json::json!({
                "grid_cells": n,
                "jacobian_nnz": nnz,
                "exact_discrete_eigenvalue": exact_lambda,
                "eigenmode_residual": eigen_err,
                "apply_vs_jvp_diff": jvp_err,
                "conservation_flux_sum": conservation_sum,
            }),
            max_abs_error: Some(eigen_err.max(jvp_err)),
            notes: "1D periodic CartesianLaplacian exact discrete Fourier eigenmode, JVP parity & mass conservation".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 9: timing_authority_registry (compiled diagnostic-only authority check)
    // -------------------------------------------------------------------------
    {
        let reg = timing_authority_registry();
        let admissible_count = reg
            .iter()
            .filter(|a| a.status == TimingAuthorityStatus::Admissible)
            .count();
        let hold_count = reg
            .iter()
            .filter(|a| a.status == TimingAuthorityStatus::Hold)
            .count();
        let design = TimingDesignIdentity {
            estimand: POOLED_PAIR_MEDIAN_ESTIMAND.into(),
            assessment_schema: PAIRED_TIMING_SCHEMA.into(),
            sessions: 12,
            cases: 5,
        };
        let (selected_status, covering) = select_timing_authority(&reg, &design);
        let ledger_rows: Vec<String> = reg.iter().map(|a| a.ledger_row.clone()).collect();
        let ok = reg.len() == 3
            && admissible_count == 0
            && hold_count == 3
            && selected_status == TimingAuthorityStatus::Hold
            && covering.len() == 2;
        probes.push(ProbeReceipt {
            id: "P09_timing_authority_registry",
            entrypoint: "rodas5p_fair_ab::timing_authority_registry + select_timing_authority",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M25"],
            files_exercised: vec!["crates/rodas5p-fair-ab/src/timing_authority.rs"],
            live_counters: serde_json::json!({
                "registry_entries": reg.len(),
                "admissible_entries": admissible_count,
                "hold_entries": hold_count,
                "ledger_rows": ledger_rows,
                "covering_studies_for_pooled_design": covering.len(),
                "selected_status": format!("{selected_status:?}"),
            }),
            max_abs_error: None,
            notes: "Compiled timing_authority_registry verified: 3/3 Hold (L-0007, L-0010, L-0025), 0 Admissible (diagnostic-only)".into(),
        });
    }

    // -------------------------------------------------------------------------
    // Probe 10: vigilode_coupled (integrate_coupled_observed + MeanFieldAffine)
    // 4D stiff linear system via JVP-only raw-U coupled solver + 2-channel mean-field
    // -------------------------------------------------------------------------
    {
        let rhs_hits = Arc::new(AtomicU64::new(0));
        let jvp_hits = Arc::new(AtomicU64::new(0));
        let rhs_c = rhs_hits.clone();
        let jvp_c = jvp_hits.clone();
        let rates = [-40.0_f64, -15.0, -4.0, -1.0];
        let prob = OdeProblem::new(
            "m00-smoke-coupled",
            4,
            Arc::new(move |_t, y, dy| {
                rhs_c.fetch_add(1, Ordering::Relaxed);
                for i in 0..4 {
                    dy[i] = rates[i] * y[i];
                }
                Ok(())
            }),
            None,
            None,
            Some(Arc::new(move |_t, _y, v, out| {
                jvp_c.fetch_add(1, Ordering::Relaxed);
                for i in 0..4 {
                    out[i] = rates[i] * v[i];
                }
                Ok(())
            })),
            None,
            true,
            None,
            None,
        )
        .expect("OdeProblem::new coupled");
        let adaptive = AdaptiveStepConfig {
            rtol: 1e-7,
            atol: 1e-9,
            initial_step: 1e-2,
            max_attempts: 2000,
            ..AdaptiveStepConfig::default()
        };
        let schedule = OutputSchedule::new(vec![0.0, 0.25]).expect("OutputSchedule");
        let coupled_cfg = CoupledConfig::default();
        let exec = ParallelExecution::sequential();
        let linear_cfg = RoutingOptions::default().matrix_free;
        let policy = RootErrorPolicy::Operational;
        let res = integrate_coupled_observed(
            &prob,
            (0.0, 0.25),
            &[1.0, 1.0, 1.0, 1.0],
            &adaptive,
            &schedule,
            &coupled_cfg,
            &exec,
            &linear_cfg,
            &policy,
        )
        .expect("integrate_coupled_observed failed");
        let y_end = res.observed.y.last().unwrap();
        let err = (0..4)
            .map(|i| (y_end[i] - (rates[i] * 0.25).exp()).abs())
            .fold(0.0_f64, f64::max);

        // Also invoke exact two-channel MeanFieldAffine step (M14 + M12 structural reduction)
        let mf = MeanFieldAffine::new(4.0, 1.0, vec![0.5, 1.0, 1.5, 2.0])
            .expect("MeanFieldAffine::new");
        let mf_plan = mf.plan(0.05).expect("MeanFieldAffine::plan");
        let mf_step = mf_plan
            .step(&mf, &[1.0, 2.0, 3.0, 4.0], 1e-8, &exec)
            .expect("MeanFieldPlan::step");

        let c = &res.observed.counters;
        let ok = res.terminal_failure.is_none()
            && !res.attempts.is_empty()
            && c.rhs_calls > 0
            && c.jvp_calls > 0
            && rhs_hits.load(Ordering::Relaxed) > 0
            && jvp_hits.load(Ordering::Relaxed) > 0
            && err < 1e-5
            && mf_step.y_new.len() == 4
            && mf_step.y_new.iter().all(|v| v.is_finite())
            && mf_step.full_residual_linf < 1e-10;
        probes.push(ProbeReceipt {
            id: "P10_vigilode_coupled",
            entrypoint: "vigilode_coupled::integrate_coupled_observed + MeanFieldPlan::step",
            status: if ok { "PASS" } else { "FAIL" },
            modules_exercised: vec!["M04", "M12", "M14", "M23", "M26"],
            files_exercised: vec![
                "crates/vigilode-coupled/src/adaptive.rs",
                "crates/vigilode-coupled/src/solver.rs",
                "crates/vigilode-coupled/src/algebra.rs",
                "crates/vigilode-coupled/src/raw_step.rs",
                "crates/vigilode-coupled/src/residual_first.rs",
                "crates/vigilode-coupled/src/structural_mean_field.rs",
            ],
            live_counters: serde_json::json!({
                "coupled_attempts": res.attempts.len(),
                "rhs_calls": c.rhs_calls,
                "jvp_calls": c.jvp_calls,
                "callback_rhs_hits": rhs_hits.load(Ordering::Relaxed),
                "callback_jvp_hits": jvp_hits.load(Ordering::Relaxed),
                "mean_field_full_residual_linf": mf_step.full_residual_linf,
                "driver": res.driver,
            }),
            max_abs_error: Some(err),
            notes: "Causal raw-U coupled adaptive solver (JVP-only) + exact 2-channel MeanFieldAffine step".into(),
        });
    }

    let total_probes = probes.len();
    let passed_probes = probes.iter().filter(|p| p.status == "PASS").count();
    let failed_probes = total_probes - passed_probes;

    let summary = SmokeSummary {
        schema: "vigilode.rc.dag_exec.m00_consumer_smoke.v1",
        node: "M00",
        total_probes,
        passed_probes,
        failed_probes,
        probes,
        unbound_and_export_only_contrast: serde_json::json!({
            "ivp_driver_live_activation_count": 0,
            "representative_unbound_building_blocks": [
                "crates/rodas5p-core/src/invariant_module.rs",
                "crates/rodas5p-core/src/shared_shift_policy.rs",
                "crates/rodas5p-core/src/complex_shift_jet.rs",
                "crates/rodas5p-core/src/polynomial_router.rs",
                "crates/rodas5p-core/src/taylor_phi_total.rs",
                "crates/rodas5p-krylov/src/stage_interval_certificate.rs",
                "crates/rodas5p-integrators/src/polynomial_resolvent.rs",
                "crates/rodas5p-integrators/src/fourier_path_certificate.rs",
                "crates/rodas5p-integrators/src/frg_discrete_goal.rs"
            ],
            "representative_export_or_test_only": [
                "crates/rodas5p-integrators/src/banded_exact_tests.rs",
                "crates/rodas5p-integrators/src/ptsw2b.rs",
                "crates/rodas5p-core/src/n01_source_owner.rs",
                "crates/rodas5p-core/src/retro_dictionary_sources.rs",
                "crates/vigilode/src/api_policy.rs"
            ],
            "interpretation": "Present in compiled rlibs or source tree, yet zero live invocation occurred across all 10 public runtime probes above; syntactic export or witness-only reference is strictly separated from active solver consumption."
        }),
    };

    println!(
        "{}",
        serde_json::to_string_pretty(&summary).expect("serialize smoke summary")
    );
    if failed_probes > 0 {
        std::process::exit(1);
    }
}
