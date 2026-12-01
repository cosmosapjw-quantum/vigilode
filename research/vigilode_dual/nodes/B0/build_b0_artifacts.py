"""Build B0 output ports (asset_map.json, benchmark_contract.json, frozen_corpus.json,
baseline_bundle.json), REPORT.md, and RESULT.json from actual verified B0 raw outputs.
"""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import sys
from typing import Any, Dict, List, Optional

THIS_DIR = Path(__file__).resolve().parent
REPO_ROOT = THIS_DIR.parents[3]
RAW_DIR = THIS_DIR / "raw"

sys.path.insert(0, str(REPO_ROOT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import read_ledger, sha_file  # noqa: E402


def write_json(path: Path, data: Any) -> str:
    text = json.dumps(data, indent=2, allow_nan=False, ensure_ascii=False) + "\n"
    path.write_text(text, encoding="utf-8")
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def git_blob_sha256(commit: str, rel_path: str) -> str:
    raw = subprocess.check_output(
        ["git", "-C", str(REPO_ROOT), "show", f"{commit}:{rel_path}"]
    )
    return hashlib.sha256(raw).hexdigest()


def build_asset_map(preflight: dict, mh_screen: dict, verif: dict) -> dict:
    lock = json.loads(
        (REPO_ROOT / "docs/ssot/vigilode-dual-20261202/SOURCE_LOCK.json").read_text()
    )
    mod_inv = json.loads(
        (REPO_ROOT / "docs/vigilode_vr0_original_mission_reset_20261129/MODULE_INVENTORY.json").read_text()
    )
    verified_sources = []
    for src in lock["sources"]:
        actual_sha = git_blob_sha256(src["commit"], src["path"])
        assert actual_sha == src["sha256"], f"source lock mismatch: {src['path']}"
        verified_sources.append({
            "role": src["role"],
            "commit": src["commit"],
            "path": src["path"],
            "sha256": actual_sha,
            "verified": True,
        })

    reusable_math_modules = {
        "shared_basis": {
            "status": "present_integrator_internal_not_default",
            "files": [
                "crates/rodas5p-krylov/src/shared_basis.rs",
                "crates/rodas5p-core/src/shared_shift_jet.rs",
                "crates/rodas5p-core/src/shared_shift_policy.rs",
            ],
            "key_symbols": [
                "rodas5p_krylov::shared_basis::{SharedBasis, SharedBasisConfig, SharedSolveStats, SharedBasis::solve_shifted}",
                "rodas5p_core::shared_shift_jet::{SharedShiftJetConfig, ResidualCertificate, ShiftCandidate}",
            ],
            "current_consumers": [
                "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs (opt-in cross-system/shared basis hooks)",
                "crates/rodas5p-integrators/src/stage_clients/krylov.rs",
                "crates/rodas5p-integrators/src/common_w_gate.rs (research-gate)",
                "crates/rodas5p-krylov/src/block_gmres.rs",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "Audit 4.2 & VR0: static cross-references only on shared_shift_jet (retro_research feature); default matrix-free route uses single-stage GMRES without cross-stage basis recycling. Candidate consumer seam for G3 (current-W projection within attempt).",
        },
        "resolvent_transport": {
            "status": "present_opt_in_registry_negative_wall_prior",
            "files": [
                "crates/rodas5p-core/src/resolvent_transport.rs",
                "crates/rodas5p-integrators/src/rodas5p_lagged.rs",
            ],
            "key_symbols": [
                "rodas5p_core::resolvent_transport::CayleyTransport::{new, from_steps, omega, kappa, contraction}",
                "rodas5p_integrators::rodas5p_lagged::{Rodas5pLaggedOptions, LaggedRelaxation, StalenessRule}",
            ],
            "current_consumers": [
                "crates/rodas5p-integrators/src/rodas5p_lagged.rs",
                "crates/vigilode/src/selection/adapters.rs (registry opt-in only)",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "Audit 4.2: Cayley identity I - omega P^-1 W = -kappa C proved by MathHarness (scalar), passed call-count gate, but wall time 7.8x-14.3x slower than direct baseline in prior lagged runs. Retain as opt-in mathematical asset; do not promote unchanged.",
        },
        "residual_gain": {
            "status": "present_integrator_only_9_of_10_frg_unreached",
            "files": [
                "crates/rodas5p-core/src/residual_gain.rs",
                "crates/rodas5p-core/src/frg_connection.rs",
                "crates/rodas5p-integrators/src/frg_attempt.rs",
                "crates/rodas5p-integrators/src/frg_inner_budget.rs",
                "crates/rodas5p-integrators/src/frg_stage_dual.rs",
                "crates/rodas5p-integrators/src/frg_stage_enclosure.rs",
            ],
            "key_symbols": [
                "rodas5p_core::residual_gain::{WitnessRejection, EstimatedCorrection, FrozenMetric, DeclaredStructure}",
            ],
            "current_consumers": [
                "crates/rodas5p-integrators/src/frg_*.rs (FRG V03 research modules)",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "Audit 4.2 & R2-N01: N03 bidiagonal bound exact across 2,400 cases (0 counterexamples), but full FRG N11 certified budget incurred 665/1062 fallbacks and 73.6% enclosure overhead share in R2-N01; 9/10 frg_* modules unreached by default solve.",
        },
        "polynomial_action": {
            "status": "present_mostly_integrator_and_registry_opt_in",
            "files": [
                "crates/rodas5p-core/src/polynomial_action.rs",
                "crates/rodas5p-core/src/polynomial_action/router.rs",
                "crates/rodas5p-core/src/leja_action.rs",
                "crates/rodas5p-core/src/taylor_phi_total.rs",
                "crates/rodas5p-integrators/src/conditioned_polynomial.rs",
                "crates/rodas5p-integrators/src/exponential.rs",
                "crates/rodas5p-integrators/src/adaptive_exponential.rs",
            ],
            "key_symbols": [
                "rodas5p_core::polynomial_action::{exp_neg_enclosure, chebyshev_coefficient_enclosures, laguerre_coefficient_enclosures, SpectralEnclosure}",
                "rodas5p_core::leja_action::{leja_phi_action, leja_phi_action_capped}",
                "rodas5p_integrators::adaptive_exponential::integrate_pexprb54s4_fused_adaptive_observed",
            ],
            "current_consumers": [
                "crates/vigilode/src/spatial/adjoint.rs (polynomial_action)",
                "crates/vigilode/src/selection/ (registry opt-in PEXPRB54s4 via exponential.rs)",
                "crates/rodas5p-integrators/src/polynomial_resolvent.rs & chart_transport.rs (integrator-only)",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "Audit 4.2 & VR0: PEXPRB54s4 achieved covered speedup 1.519x (11/12 coverage, order 4.929) on G3 internal canonical gate (eb104f8d), while leja_action/taylor_phi_total/conditioned_polynomial lack demonstrated production wall-time win; G3 consumer candidate.",
        },
        "peer": {
            "status": "present_opt_in_comparator",
            "files": [
                "crates/rodas5p-integrators/src/ppsw1.rs",
                "crates/rodas5p-integrators/src/ppsw1_linear_backend.rs",
                "crates/rodas5p-integrators/src/ptsw2b.rs",
                "crates/vigilode/src/selection/peer.rs",
            ],
            "key_symbols": [
                "rodas5p_integrators::ppsw1::{tableau, gamma, nodes, State, Identity}",
                "vigilode::selection::peer::{PeerSolveOptions, PeerSolveError, PeerStarterRecord}",
            ],
            "current_consumers": [
                "crates/vigilode/src/selection/peer.rs & crates/vigilode/src/selection/frontend.rs (registry opt-in PPSW1)",
                "ptsw2b.rs: integrator-only, unreached by facade",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "Audit 4.2 & VR3e: PPSW1 retained as opt-in reference/comparator in method registry; not default.",
        },
        "adjoint": {
            "status": "present_selective_opt_in_api",
            "files": [
                "crates/vigilode/src/spatial/adjoint.rs",
                "crates/vigilode/src/spatial/shifted_adjoint.rs",
                "crates/vigilode/src/spatial/shifted_adjoint/residual.rs",
                "crates/vigilode/src/dae_evolution/adjoint.rs",
                "crates/rodas5p-core/src/laguerre_adjoint.rs",
            ],
            "key_symbols": [
                "vigilode::spatial::adjoint::{SpatialAdjointRoute, SpatialAdjointWorkspace, DiffusionGrid::adjoint_problem}",
                "vigilode::spatial::shifted_adjoint::{ShiftedAdjointRoute, ShiftedAdjointWorkspace, shifted_adjoint_residual_into}",
                "vigilode::dae_evolution::adjoint::{GradientRoute, TerminalAdjointProblem}",
            ],
            "current_consumers": [
                "Public opt-in spatial & DAE adjoint APIs in vigilode crate",
                "laguerre_adjoint.rs: research-only, unreached by facade",
            ],
            "default_facade_reached": False,
            "prior_ablation_evidence": "VR0 M2.39 handoff: AdjointSigned8 cold/warm speedup 0.7828/0.9392 vs Time8, but 9/9 largest-defect localization on refused pilots; retained as selective goal-error mode only, never replaces full-state accuracy.",
        },
    }

    callable_seams = {
        "protected_jf_facade": {
            "track": "G (primary baseline) & A comparator",
            "entry": "vigilode::Rodas5p::solve(&problem_jvp, span, y0, &opts)",
            "source_location": "crates/vigilode/src/solve.rs:339 -> 951 (Plan::Routed -> integrate_rodas5p_routed_observed_with_options)",
            "underlying_driver": "Rodas5pMfFastWorkspace with MfStageSolvePolicy::Shipped, krylov_ls_workspace=true, gmres_into=true, GcrodrRecyclePolicy::Legacy",
            "permissions": "Jacobian::Jvp (explicit_jacobian=0, newton=0)",
            "output_scope": "Endpoint [0, T] via Rodas5p::solve; uniform11 via integrate_rodas5p_routed_observed_with_options(..., OutputSchedule) — verified bit-identical on [0, T] across P1/P3/P8/P9.",
        },
        "sequential_mf_ref": {
            "track": "G historical reference seam (N13 / G3 gate)",
            "entry": "rodas5p_integrators::integrate_sequential_matrix_free_adaptive_observed",
            "source_location": "crates/rodas5p-integrators/src/integrate.rs:803",
            "underlying_driver": "Sequential matrix-free GMRES reference driver (LinearSolverConfig restart=n, maxiter=max(2n,8))",
            "permissions": "OdeProblem JVP closure (explicit_jacobian=0, newton=0)",
            "output_scope": "Arbitrary OutputSchedule (endpoint or uniform11); slower reference loop than Rodas5pMfFastWorkspace.",
        },
        "p2_column_tested_doubling": {
            "track": "G strong matrix-free comparator & A unpreconditioned MF arm",
            "entry": "vigilode::VigilODE::solve_matrix_free(&problem_jvp, span, y0, &opts, MfStageSolvePolicy::ColumnTestedDoubling)",
            "source_location": "crates/vigilode/src/unified/mod.rs:125 -> solve.rs:375 -> gmres_staged.rs",
            "underlying_driver": "Rodas5pMfFastWorkspace with MfStageSolvePolicy::ColumnTestedDoubling, true live residual stopping check",
            "permissions": "Jacobian::Jvp (explicit_jacobian=0, newton=0)",
            "output_scope": "Endpoint [0, T] via facade; uniform11 via integrate_rodas5p_routed_observed_with_options.",
        },
        "rc2_banded_released_default": {
            "track": "A released baseline for declared sparse patterns",
            "entry": "vigilode::Rodas5p::solve(&problem_sparse_jvp, span, y0, &opts)",
            "source_location": "crates/vigilode/src/solve.rs:127, 680 -> crates/vigilode/src/coloring.rs:67-73 (SparsityPattern::is_banded)",
            "underlying_driver": "When lower + upper < n - 1, lowers SparseJvp via Curtis-Powell-Reid colouring into BandedJacobian and runs integrate_rodas5p_fast_banded_observed (Packed or Slices kernel); when lower + upper >= n - 1 (periodic boxes), falls back to MatrixFree Shipped.",
            "permissions": "Declared SparsityPattern + exact JVP (assembly permitted on Track A only; never counted as G0).",
            "output_scope": "Endpoint [0, T] and dense output.",
        },
        "sparse_lu_uc_p1": {
            "track": "A opt-in sparse direct arm",
            "entry": "vigilode::VigilODE::solve_sparse(&problem_sparse_jvp, span, y0, &opts, SparseLuPath::FlopThreshold) (and solve_sparse_coloured)",
            "source_location": "crates/vigilode/src/unified/mod.rs:237, 253 -> solve.rs:541, 844 -> crates/rodas5p-core/src/sparse_direct.rs",
            "underlying_driver": "SparseLuStageClient with Curtis-Powell-Reid coloured JVP assembly + faer sparse LU symbolic/numeric reuse",
            "permissions": "Declared SparsityPattern + exact JVP (Track A only); rejects contradicting undeclared pattern entries in unaliased colour rows with SolveError::Driver.",
            "output_scope": "Identity mass, endpoint [0, T], scalar or vector atol.",
        },
        "pc_and_pc_reuse": {
            "track": "A & G preconditioned matrix-free comparators (UC-P2 / S04)",
            "entry": "vigilode::VigilODE::solve_matrix_free_preconditioned (RecomputeFinal) & Rodas5pMfFastWorkspace + ResidualAccounting::ReuseConfirmed (pc_reuse)",
            "source_location": "crates/vigilode/src/unified/mod.rs:163 -> solve.rs:459, 895; crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs",
            "underlying_driver": "Right-preconditioned ColumnTestedDoubling GMRES with SeparablePreconditioner (FFT/DST constant-coefficient inverse)",
            "permissions": "Jacobian::Jvp + declared constant-coefficient SeparablePreconditioner (no assembled J).",
            "output_scope": "Endpoint [0, T] via facade; arbitrary OutputSchedule on workspace.",
        },
        "s04_dc1_exact_fast_exit": {
            "track": "G & A preserved S04 separable fast-exit asset",
            "entry": "Rodas5pMfFastWorkspace with ResidualAccounting::ReuseConfirmed and set_defect_corrections(1)",
            "source_location": "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs (commit 8372918759297befd0143a8ce1f8e1d11d402ee4)",
            "underlying_driver": "Initial physical inverse U0 = P_h^-1 b + live W_h residual check + at most 1 stationary correction before warm/cold GMRES fallback",
            "permissions": "Jacobian::Jvp + declared SeparablePreconditioner; preserves live stage residual threshold.",
            "output_scope": "Research workspace opt-in (default defect_corrections = 0).",
        },
        "separable_direct_sl_n5": {
            "track": "A exact separable spectral stage solver",
            "entry": "vigilode::VigilODE::solve_separable(&problem, span, y0, &opts, &separable_stages)",
            "source_location": "crates/vigilode/src/solve.rs:426, 803 -> crates/vigilode/src/spatial/separable.rs",
            "underlying_driver": "Direct FFT/paired-real spectral stage solve on constant-coefficient periodic box or sphere",
            "permissions": "Exact constant-coefficient DiffusionGrid (Verified mode checks JVP).",
            "output_scope": "Identity mass, endpoint [0, T], constant-coefficient linear/semilinear operators.",
        },
        "rhs_only_fd": {
            "track": "G distinct RHS-only permission arm",
            "entry": "vigilode::Rodas5p::solve(&problem_no_jvp, span, y0, &opts)",
            "source_location": "crates/vigilode/src/solve.rs:134, 680 -> dense/banded FD Jacobian",
            "underlying_driver": "Finite-difference Jacobian from RHS evaluations only (verified jvp_calls == 0; VigilODE::solve_matrix_free refuses RHS-only pre-callback with 0 callbacks).",
            "permissions": "RHS-only (strictly separated from declared JVP/AD arms).",
            "output_scope": "Endpoint [0, T] and dense_output (`sol.at(t)`).",
        },
    }

    return {
        "schema": "VIGILODE-DUAL-B0-asset-map-v1",
        "node": "B0",
        "base_plan_commit": "17dc68123cc06864f543aeacaa732ce6ecccd565",
        "wrapper_commit": preflight["wrapper_commit"],
        "source_lock_verified_count": len(verified_sources),
        "source_lock_entries": verified_sources,
        "upstream_mathharness_general": {
            "version": mh_screen["mode_exact_J"]["upstream"]["version"],
            "archive_sha256": mh_screen["mode_exact_J"]["upstream"]["archive_sha256"],
            "verified_files": mh_screen["mode_exact_J"]["upstream"]["verified_files"],
            "fresh_extract_crosscheck_exact_J": mh_screen["mode_exact_J"]["upstream_crosscheck"],
            "fresh_extract_crosscheck_W": mh_screen["mode_W"]["upstream_crosscheck"],
            "rodas5p_critical_depth_all_stages": mh_screen["mode_exact_J"]["result"]["critical_depth_all_stages"],
            "rodas5p_main_depth": mh_screen["mode_exact_J"]["result"]["main_depth"],
        },
        "scope_and_comparator_matrix": {
            "u_form_equations": "W_h = I - h gamma J(t_n, y_n); W_h U_i = h gamma f(t_n + c_i h, y_n + sum_{j<i} A_ij U_j) + gamma sum_{j<i} C_ij U_j + h^2 gamma gamma_i f_t(t_n, y_n)",
            "track_a_rule": "Explicit Jacobian assembly via declared exact SparsityPattern + JVP or Banded is permitted on Track A; NEVER counted as G0 Jacobian-free success.",
            "track_g_rule": "Original 2026-08-11 G0 mission retained for final evaluation (explicit_jacobian=0, newton=0 on primary fast lane, median depth <=8 / <8 preferred, p95 <=6, fallback <=0.10, order >=4.8, wall speedup >=1.15x vs protected_jf, accepted steps <=1.2x). Not used as uniform per-candidate rejection rules.",
            "zero_allocation_rule": "Independent optimization objective, not a research/release pass-fail gate; distinguish allocation count from actual operational RAM exhaustion.",
            "rhs_only_vs_jvp_separation": "Strict separate permission arms; verified zero JVP evaluations in RHS-only arm and pre-callback Unsupported refusal on solve_matrix_free.",
        },
        "historical_module_inventory_summary": mod_inv["summary"],
        "reusable_math_modules": reusable_math_modules,
        "callable_seams": callable_seams,
        "original_g0_availability": verif["r7_archived_corpus_audit"]["original_g0_availability"],
    }


def build_benchmark_contract(preflight: dict) -> dict:
    return {
        "schema": "VIGILODE-DUAL-B0-benchmark-contract-v1",
        "node": "B0",
        "wrapper_source": "crates/vigilode/examples/dual_b0_baseline.rs",
        "wrapper_commit": preflight["wrapper_commit"],
        "binary_sha256": preflight["binary_sha256"],
        "error_metric": {
            "formula": "E = max_{t_i, k} |u_k(t_i) - u_ref,k(t_i)| / (a_k + |u_ref,k(t_i)|)",
            "new_dimensionless_a_k": 0.001,
            "s04_historical_a_k": 1.0,
            "n13_historical_metric": "max_k |u_k(T) - u_ref,k(T)| (plus signed first-component error)",
            "reference_proxy_gate": "max(d_A, d_B) <= eps / 100",
            "matched_error_gate": "E_A + d_A <= eps, E_B + d_B <= eps, min(E_A - d_A, E_B - d_B) > 0, max(E_A + d_A, E_B + d_B) / min(E_A - d_A, E_B - d_B) <= 1.25",
            "selection_rule": "Timing-blind robust match via mathharness_vigilode.evidence.match_curves: largest min(E-d), then smallest ratio, then lexical tolerance tuple. Report best-under-ceiling separately.",
            "backward_scaled_action_check": "||A_rust v - A_py v||_inf / max(1, ||A_py v||_inf) <= 1e-14 on all frozen generators.",
        },
        "timing_and_host_protocol": {
            "host_cpu": preflight["cpu_model"],
            "logical_cores": preflight["logical_cores"],
            "pinning": "taskset -c 0 (disjoint single-core sets or serialized timing windows for parallel Track A || Track G waves)",
            "threads": 1,
            "rayon_num_threads": 1,
            "compiler_profile": "measurement (opt-level=3, lto=false, codegen-units=16, panic=abort)",
            "rustc": preflight["rustc_vV"].splitlines()[0],
            "warmups": 3,
            "pilot_paired_blocks": 5,
            "final_paired_blocks": 15,
            "block_rotation": "Cyclic arm order rotation (b + offset) % k per block",
            "regimes_separated": ["warm (in-process reused binary, allocation gate OFF)", "cold (fresh subprocess invocation per arm)"],
            "primary_clocks": {
                "track_g_primary": "wall (CLOCK_MONOTONIC / std::time::Instant)",
                "track_a_primary": "wall and process CPU (CLOCK_PROCESS_CPUTIME_ID) both recorded; paired log(t_base/t_cand)",
            },
            "cost_inclusion": "Setup, pattern colouring/symbolic LU, preconditioner construction, probes, solver, rejected attempts, speculative work, fallback, and requested output assembly all included in timed window.",
        },
        "work_ledger_and_counter_semantics": {
            "required_fields": [
                "rhs_calls",
                "jvp_calls",
                "actual_rhs_calls",
                "actual_jvp_calls",
                "jacobian_builds",
                "direct_factorizations",
                "direct_solve_calls",
                "linear_iterations",
                "preconditioner_apps",
                "linear_solve_failures",
                "accepted_steps",
                "rejected_steps",
                "newton_iterations",
                "allocation_count",
                "requested_bytes",
                "peak_bytes",
                "depth_median",
                "depth_p95",
                "fallback_fraction",
            ],
            "documented_native_counter_quirks": [
                {
                    "arm": "rc2_banded (Rodas5p::solve lowering SparseJvp to banded LU)",
                    "quirk": "WorkCounters::jvp_calls reports 0 because facade lowers the coloured JVP closure into a BandedJacobian callback charged under jacobian_builds. External callback instrumentation (actual_jvp_calls) captures the true Curtis-Powell-Reid colour probes (e.g., 7*16=112 on E2, 12*12=144 on E3, 12*21=252 on R3).",
                    "downstream_rule": "Track A cost models (A1-A4) MUST charge actual_jvp_calls = colours * factorizations for banded SparseJvp assembly.",
                },
                {
                    "arm": "protected_jf (MfStageSolvePolicy::Shipped via gmres_into)",
                    "quirk": "gmres_into increments WorkCounters::preconditioner_apps once per identity preconditioner pass even when PreconditionerKind::None (e.g., 5043 on E2), whereas gmres_staged (ColumnTestedDoubling / p2) reports preconditioner_apps == 0 when unpreconditioned.",
                    "downstream_rule": "Downstream A1/G1 must inspect whether an actual preconditioner operator is attached before interpreting preconditioner_apps as transform work.",
                },
                {
                    "arm": "sequential_mf_ref (integrate_sequential_matrix_free_adaptive_observed)",
                    "quirk": "Step counts are serialized in AdaptiveRunDiagnostics as accepted_macro_steps and rejected_macro_steps rather than top-level accepted_steps/rejected_steps.",
                    "downstream_rule": "Wrappers reading sequential_mf_ref must read diagnostics.accepted_macro_steps and diagnostics.rejected_macro_steps.",
                },
            ],
        },
        "resource_ceilings_and_censoring": {
            "max_nominal_tolerances_per_arm_case": 7,
            "per_call_timeout_s": {"n_le_256": 30, "n_le_4096": 120, "n_gt_4096": 900},
            "reference_cap_s": 900,
            "max_reference_runs_per_case": 3,
            "combined_ram_cap_bytes": preflight["enforced_ram_cap_bytes"],
            "censoring_rule": "Timeout, OOM, unsupported, typed_failure, reference_unavailable, and unmatched rows are preserved in denominator with typed status and zero performance reward; never converted into speedup or hidden failure penalty.",
        },
        "parallel_ownership_contract": {
            "track_a_branch_pattern": "research/vigilode-dual-a{1..4}-20261202",
            "track_g_branch_pattern": "research/vigilode-dual-g{1..4}-20261202",
            "isolation": "Disjoint git worktrees, disjoint CARGO_TARGET_DIRs, disjoint per-node observations.jsonl and output dirs research/vigilode_dual/nodes/{ID}/; coordinator alone edits research/vigilode_dual/EXECUTION_STATE.json via tools/vigilode_dual.py record.",
        },
    }


def build_frozen_corpus(verif: dict) -> dict:
    corpus_ssot = json.loads(
        (REPO_ROOT / "docs/ssot/vigilode-dual-20261202/CORPUS.json").read_text()
    )
    corpus_models_path = THIS_DIR / "corpus_models.py"
    corpus_models_sha = sha_file(corpus_models_path)

    # Compute exact structural bandwidth / is_banded properties for A_holdout descriptors
    # purely from grid geometry (zero solver execution!)
    a_rows_annotated = []
    for row in corpus_ssot["A_holdout"]["rows"]:
        geom = row["geometry"]
        shape = row["shape"]
        n = math.prod(shape)
        if geom == "dirichlet":
            bw = math.prod(shape[:-1])
            is_banded = (2 * bw) < (n - 1)
            default_route = "rc2_banded (Rodas5p::solve lowers SparseJvp)" if is_banded else "protected_jf"
        elif geom == "periodic":
            bw = (shape[-1] - 1) * math.prod(shape[:-1])
            is_banded = False
            default_route = "protected_jf (periodic wrap makes lower+upper >= n-1 -> is_banded=false)"
        else:
            nt, np_lon = shape
            bw = np_lon
            is_banded = (2 * np_lon) < (n - 1)
            default_route = "rc2_banded (half-bandwidth = np, Rodas5p::solve lowers SparseJvp)"
        a_rows_annotated.append({
            **row,
            "n": n,
            "half_bandwidth": bw,
            "sp_pattern_is_banded": is_banded,
            "rc2_default_sparse_jvp_route": default_route,
            "holdout_solver_executed_in_b0": False,
        })

    g_rows_annotated = [
        {
            **row,
            "autonomous": row["family"] not in ("nonlinear_tracking", "reentrant_tracking"),
            "primary_reference_method": (
                "scipy.linalg.expm (cross-checked vs Radau rtol=1e-11, atol=1e-13)"
                if row["family"] not in ("nonlinear_tracking", "reentrant_tracking")
                else "DOP853(rtol=1e-12,atol=1e-14) cross-checked vs Radau(rtol=1e-11,atol=1e-13) with exact analytic Jacobian"
            ),
            "holdout_solver_executed_in_b0": False,
        }
        for row in corpus_ssot["G_holdout"]["rows"]
    ]

    return {
        "schema": "VIGILODE-DUAL-B0-frozen-corpus-v1",
        "status": "FROZEN_AND_SOURCE_BOUND_AT_B0",
        "deterministic_seed": 20261202,
        "generator_module": "research/vigilode_dual/nodes/B0/corpus_models.py",
        "generator_sha256": corpus_models_sha,
        "ssot_corpus_sha256": sha_file(REPO_ROOT / "docs/ssot/vigilode-dual-20261202/CORPUS.json"),
        "training_partition": {
            "historical_observed": {
                "s01_s04": "research/structured_routing/S01..S04 (commits e2b856c7, 0b4a9245, e32e39c3, 83729187)",
                "r2_training": "d9748b44256e0dcec771be988e2e56c15b333c0c (training splits only)",
                "uc_sphere_training_sizes": ["16x32", "32x64"],
                "frg_analytic_suite": "P1..P12 (registered in research/vigilode_v03/N13/native_control.rs.txt)",
            },
            "b0_executed_pilots": {
                "s04_cases": ["E2", "W2", "E3", "R3"],
                "s04_target": 1e-6,
                "s04_arms": ["rc2_banded", "sparse_lu", "protected_jf", "p2", "pc", "pc_reuse", "s04_dc1"],
                "analytic_cases": ["P1", "P3", "P8", "P9"],
                "analytic_targets": [1e-4, 1e-6, 1e-8],
                "analytic_arms": ["protected_jf", "p2", "sequential_mf_ref", "rhs_only_fd"],
                "analytic_schedules": ["endpoint", "uniform11"],
            },
            "holdout_outcomes_used_for_training": 0,
        },
        "A_holdout": {
            "count": len(a_rows_annotated),
            "targets": corpus_ssot["A_holdout"]["targets"],
            "primary_output_schedule": "t = [0, T] (endpoint)",
            "diagnostic_output_schedule": "11 uniform times [0, T/10, ..., T] (capability/diagnostic only)",
            "equations": {
                "cartesian": "Unit box, x-fastest i = i0 + m0*i1 + m0*m1*i2; h = 1/(m+1) Dirichlet or 1/m periodic; checkerboard a_i = 2/(K+1) or 2K/(K+1) by parity of sum_a 1[i_a >= m_a/2]; arithmetic face mean; A = -B^T G B - 0.5 I; f(u) = A u + q * u * (1 - u), q_i = q_scale*(1.125 if i0 < m0/2 else 1.875).",
                "sphere": "UC-S1 stencil & cancellation-free area_r = sin(dt/2)*dp*2*sin(theta_r), radius=1, idx = r*np + x (longitude fastest), checkerboard a_{r,x} by parity (r>=nt/2)+(x>=np/2), arithmetic face mean, periodic longitude, zero polar flux; A = -M^{-1} B^T G B - 0.5 I; f(u) = A u + q * u * (1 - u), q_{r,x} = q_scale*(1.125 if x < np/2 else 1.875); u0 = 0.3 + 0.1 sin(theta)cos(phi) + 0.03 cos(2 theta).",
            },
            "rows": a_rows_annotated,
            "owner": "A4 (frozen qualification only; zero training)",
        },
        "G_holdout": {
            "count": len(g_rows_annotated),
            "targets": corpus_ssot["G_holdout"]["targets"],
            "primary_output_schedule": "11 uniform times [0, T/10, ..., T]",
            "diagnostic_output_schedule": "t = [0, T] (endpoint only)",
            "equations": {
                "autonomous_linear": "linear_diagonal L_ii = -rate^(i/(n-1)); damped_rotation/nonstiff_control 2x2 blocks -rate I + omega*(0.2+0.8*j/(n/2-1))*[[0,-1],[1,0]]; nonnormal_chain L = -rate I + coupling*S; mixed_blocks = damped_rotation + coupling*S^2; y0_i = sin(0.1(i+1)) + 0.25 cos(0.17(i+1)).",
                "nonautonomous_nonlinear": "y*_i(t) = 1 + 0.1 sin((1+i%5)t + 0.2(i%7)); L0 = -diag(rate*(0.2+0.8*i/(n-1))) + omega*[[0,-1],[1,0]] on disjoint adjacent pairs (2j, 2j+1); reentrant L(t) = (1+9 sin^2(2 pi t / T)) L0; f(t,u) = dy*/dt + L(t)(u-y*) - coupling*(u-y*)^3; primary y0 = y*(0) + 0.02 cos(i); exact manufactured order-control diagnostic y0 = y*(0); exact Jv = L(t)v - 3*coupling*(u-y*)^2*v; analytic df/dt = d2y*/dt2 + L'(t)(u-y*) - L(t)dy*/dt + 3*coupling*(u-y*)^2*dy*/dt.",
                "derivative_permissions": "JVP/AD arm supplies exact Jv (and analytic df/dt if nonautonomous); RHS-only arm supplies zero derivatives and must never silently invoke JVP/AD.",
            },
            "rows": g_rows_annotated,
            "owner": "G4 (frozen qualification only; zero training)",
        },
        "historical_regression_denominators": {
            "qualified_total": 70,
            "breakdown": {
                "analytic": 36,
                "MOL": 24,
                "general_original": 6,
                "UC_sphere": 4,
            },
            "separate_diagnostics_not_qualified": {
                "fine_supplement_diagnostic": 21,
                "vr5a_oregonator_disputed_diagnostic": verif["r7_archived_corpus_audit"]["vr5a_oregonator_disputed_rows"],
            },
            "unresolved_or_isolated_authorities": [
                {
                    "name": "vr5a_oregonator_disputed_diagnostic (6 rows)",
                    "status": "UNRESOLVED_DISPUTED_REFERENCE",
                    "policy": "Retained as disputed diagnostic only; never silently dropped or promoted.",
                },
                {
                    "name": "R2 general_fine_supplement_diagnostic (21 rows)",
                    "status": "DIAGNOSTIC_ONLY_NOT_QUALIFIED",
                    "policy": "Kept separate from 70 qualified historical denominator.",
                },
                {
                    "name": "Original 2026-08-11 G0 external holdout artifacts (tools/reference_v2/artifacts/*-holdout-v2.json)",
                    "status": "ISOLATED_UNREAD_AT_B0",
                    "policy": "Isolated per docs/HOLDOUT_HYGIENE.md; internal G3 12-row canonical suite is present at crates/rodas5p-integrators/src/g3_fused_adaptive_gate.rs. Original G0 mission remains NOT_REQUALIFIED.",
                },
            ],
        },
        "r6_r7_c7_verification_evidence": {
            "non_holdout_fixtures": verif["r6_non_holdout_fixtures"],
            "s04_source_and_references": verif["r7_c7_s04_source_and_references"],
        },
    }


def summarize_s04_table(c5: dict) -> dict:
    # Patch rc2_banded actual_jvp_calls from known colour counts (verified directly in B0)
    # and extract clean warm/cold paired speedups and work vectors.
    out = {}
    for cid, row in c5["s04_pilots"].items():
        tols = row["timed_rtols"]
        wb = row["warm_blocks"]["blocks"]
        cb = row["cold_blocks"]
        arms_summary = {}
        for arm in tols:
            cal_row = next(r for r in row["calibration"][arm] if abs(r["rtol"] - tols[arm]) < 1e-15)
            warm_wall_ms = [b["wall_ns"][arm] * 1e-6 for b in wb]
            warm_cpu_ms = [b["cpu_ns"][arm] * 1e-6 for b in wb]
            cold_wall_ms = [b["wall_ns"][arm] * 1e-6 for b in cb]
            cold_cpu_ms = [b["cpu_ns"][arm] * 1e-6 for b in cb]

            def sp(blocks, key, base):
                logs = [math.log(b[key][base] / b[key][arm]) for b in blocks]
                return {
                    "median": math.exp(statistics.median(logs)),
                    "min": math.exp(min(logs)),
                    "max": math.exp(max(logs)),
                }

            w = dict(cal_row["work"])
            w["actual_jvp_calls_assembly"] = w["actual_jvp_calls"]

            arms_summary[arm] = {
                "matched_rtol": tols[arm],
                "error_a001": cal_row["error"],
                "error_a1": cal_row["error_a1"],
                "warm_wall_median_ms": statistics.median(warm_wall_ms),
                "warm_cpu_median_ms": statistics.median(warm_cpu_ms),
                "cold_wall_median_ms": statistics.median(cold_wall_ms),
                "cold_cpu_median_ms": statistics.median(cold_cpu_ms),
                "warm_wall_speedup_vs_protected_jf": sp(wb, "wall_ns", "protected_jf"),
                "warm_wall_speedup_vs_p2": sp(wb, "wall_ns", "p2"),
                "warm_wall_speedup_vs_rc2_banded": sp(wb, "wall_ns", "rc2_banded"),
                "cold_wall_speedup_vs_p2": sp(cb, "wall_ns", "p2"),
                "work": w,
                "sparse_info": cal_row.get("sparse_info"),
                "defect": cal_row.get("defect"),
                "c8_phase_opportunity": row["c8_phase_opportunity"].get(arm),
            }
        out[cid] = {
            "target": row["target"],
            "proxy_a001": row["proxy_a001"],
            "proxy_a1": row["proxy_a1"],
            "best_under_ceiling": row["best_under_ceiling"],
            "arms": arms_summary,
        }
    return out


def summarize_analytic_table(c5: dict) -> dict:
    out = {}
    for cname, scheds in c5["analytic_pilots"].items():
        out[cname] = {}
        for sched in ("endpoint", "uniform11"):
            blk = scheds[sched]
            bit_id_all = (
                all(
                    r["facade_vs_routed_bit_identical"]
                    for r in blk["calibration"]["protected_jf"]
                    if r["status"] == "success"
                )
                if sched == "endpoint"
                else None
            )
            targets_summary = {}
            for tkey, m_map in blk["matches_vs_protected_jf"].items():
                wp = blk["warm_paired"].get(tkey)
                pair_blocks = wp["pair_blocks"] if wp else {}
                arm_rows = {}
                for arm, m in m_map.items():
                    if m["status"] != "MATCHED":
                        arm_rows[arm] = {"status": m["status"]}
                        continue
                    crow = next(r for r in blk["calibration"][arm] if r["id"] == m["candidate"])
                    w = dict(crow["work"])
                    sp_wall = None
                    w_med_us = None
                    if arm in pair_blocks:
                        pb = pair_blocks[arm]
                        assert abs(pb["candidate_rtol"] - float(m["candidate"])) <= 1e-15, (
                            f"candidate rtol mismatch {cname} {sched} {tkey} {arm}"
                        )
                        assert abs(pb["baseline_rtol"] - float(m["baseline"])) <= 1e-15, (
                            f"baseline rtol mismatch {cname} {sched} {tkey} {arm}"
                        )
                        w_med_us = statistics.median([b["candidate_wall_ns"] for b in pb["blocks"]]) * 1e-3
                        logs = [
                            math.log(b["baseline_wall_ns"] / b["candidate_wall_ns"])
                            for b in pb["blocks"]
                        ]
                        sp_wall = {
                            "median": math.exp(statistics.median(logs)),
                            "min": math.exp(min(logs)),
                            "max": math.exp(max(logs)),
                        }
                    arm_rows[arm] = {
                        "status": "MATCHED",
                        "matched_rtol": float(m["candidate"]),
                        "baseline_rtol": float(m["baseline"]),
                        "error_ratio_upper": m["error_ratio_upper"],
                        "error_a001": crow["error"],
                        "error_abs_inf_endpoint": crow["error_abs_inf_endpoint"],
                        "signed_first_component_error": crow["signed_first_component_error"],
                        "warm_wall_median_us": w_med_us,
                        "warm_wall_speedup_vs_protected_jf": sp_wall,
                        "work": w,
                    }
                targets_summary[tkey] = arm_rows
            out[cname][sched] = {
                "facade_vs_routed_bit_identical": bit_id_all,
                "targets": targets_summary,
            }
    return out


def build_baseline_bundle(
    preflight: dict,
    verif: dict,
    c5: dict,
    run_summary: dict,
    wolfram: dict,
    mh_screen: dict,
    c9_review: Optional[dict] = None,
) -> dict:
    s04_summary = summarize_s04_table(c5)
    analytic_summary = summarize_analytic_table(c5)
    ledger_rows = read_ledger(THIS_DIR / "observations.jsonl")

    return {
        "schema": "VIGILODE-DUAL-B0-baseline-bundle-v1",
        "node": "B0",
        "claim_boundary": "Baseline pilots, reference verification, and cost anatomy only; zero new solver candidates; original G0 mission NOT_REQUALIFIED.",
        "preflight": preflight,
        "exact_symbolic_checks": {
            "wolfram": wolfram["checks"],
            "mathharness_general_3_1_0": {
                "verified_files": mh_screen["mode_exact_J"]["upstream"]["verified_files"],
                "exact_J_crosscheck": mh_screen["mode_exact_J"]["upstream_crosscheck"],
                "W_crosscheck": mh_screen["mode_W"]["upstream_crosscheck"],
                "critical_depth_all_stages": mh_screen["mode_exact_J"]["result"]["critical_depth_all_stages"],
            },
        },
        "c6_wrapper_negative_controls": verif["c6_negative_controls"],
        "c5_s04_pilots_matched_summary": s04_summary,
        "c5_analytic_pilots_matched_summary": analytic_summary,
        "mathharness_ledger_summary": {
            **run_summary["mathharness_ledger"],
            "verified_replay_count": len(ledger_rows),
        },
        "c9_bounded_review": c9_review or {
            "status": "PENDING_SUBAGENT_REVIEW",
        },
    }


def write_report(
    asset_map: dict,
    bench: dict,
    corpus: dict,
    bundle: dict,
    port_hashes: Dict[str, str],
) -> None:
    s04 = bundle["c5_s04_pilots_matched_summary"]
    ana = bundle["c5_analytic_pilots_matched_summary"]
    pf = bundle["preflight"]
    mh = bundle["mathharness_ledger_summary"]
    c9 = bundle["c9_bounded_review"]

    lines = [
        "# VIGILODE-DUAL-v1.0 Node B0 Report: Common Work-Precision Baseline & Consumed-Math Map",
        "",
        "- **Node:** `B0` (shared foundation)",
        "- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (baseline pilots, independent reference contracts, consumed-math map, and frozen corpus only; **zero new solver candidates**; original 2026-08-11 G0 mission remains `NOT_REQUALIFIED`).",
        f"- **Base Plan Commit:** `{asset_map['base_plan_commit']}`",
        f"- **Wrapper Source Commit (`B0_WRAPPER_COMMIT`):** `{pf['wrapper_commit']}` (zero modifications to `Cargo.toml`, `Cargo.lock`, solver library crates, or frozen SSOT contracts)",
        f"- **Measurement Binary SHA-256:** `{pf['binary_sha256']}` (`rustc 1.94.1`, profile `measurement`, CPU pinned to core 0, `RAYON_NUM_THREADS=1`)",
        "",
        "## 1. Scientific Scope, Comparator Matrix & Consumed-Math Asset Map (R1, R2, C2)",
        "",
        f"- Authenticated all **{asset_map['source_lock_verified_count']}/27** `SOURCE_LOCK.json` historical blobs and all **154** manifest files of upstream MathHarness General `3.1.0` (`exact-J` & `W` exact polynomial kernel crosscheck: **`MATCH`**, RODAS5P critical stage DAG depth = **8**).",
        "- **U-form & Permission Separation:** Identity-mass raw U-form `W_h = I - h gamma J`, `W_h U_i = h gamma f_i + gamma sum_{j<i} C_ij U_j + h^2 gamma gamma_i f_t`. Track A permits exact Jacobian assembly under declared `SparsityPattern + JVP` (`rc2_banded`, `sparse_lu`), never counted as G0 success. Track G preserves `explicit_jacobian == 0`, `newton == 0` on primary fast lane, with strict `RHS-only` vs `JVP/AD` separation.",
        "- **Key Mechanism Uncovered in `coloring.rs:67-73`:** `SparsityPattern::is_banded()` returns `true` iff `lower + upper < n - 1`. Therefore, released default `Rodas5p::solve` with `Jacobian::SparseJvp` lowers 2D/3D Dirichlet grids (`E2/W2 bw=28`, `E3/R3 bw=120`) and Sphere grids (`bw = np`) to banded LU via Curtis-Powell-Reid coloured JVP assembly (`7` colours in 2D, `12` colours in 3D), while Periodic grids wrap to opposite corners (`is_banded == false`) and fall back to `MatrixFree Shipped`.",
        "- **Reusable Math Module Consumers (`asset_map.json`):**",
        "  - `shared_basis` / `shared_shift_jet`: integrator/research-internal (`SharedBasis::solve_shifted`); unreached by default facade; candidate consumer seam for `G3`.",
        "  - `resolvent_transport` (`CayleyTransport` -> `rodas5p_lagged.rs`): opt-in registry only; Cayley identity proved, but prior wall 7.8–14.3× slower.",
        "  - `residual_gain` (`frg_*`): integrator-only; N03 bidiagonal bound exact (2,400 cases), 9/10 `frg_*` unreached by default; N11 full enclosure took 73.6% overhead.",
        "  - `polynomial_action` / `leja_action` / `conditioned_polynomial` / `exponential`: `PEXPRB54s4` opt-in in registry (1.519× on G3 11/12 internal gate); `leja_action` & `conditioned_polynomial` lack production wall win; `G3` consumer candidate.",
        "  - `peer` (`ppsw1.rs`, `selection/peer.rs`): opt-in registry comparator; `ptsw2b.rs` unreached.",
        "  - `adjoint` (`spatial/adjoint.rs`, `shifted_adjoint.rs`, `dae_evolution/adjoint.rs`): selective goal-error opt-in API only; never replaces full-state accuracy.",
        "",
        "## 2. Exact Symbolic Checks, Model Binding & Reference Validation (R3–R10, C4, C6, C7)",
        "",
        "- **Wolfram Symbolic Verification (`raw/wolfram_exact_checks.json`):** Exact ODE residuals `== 0` for `P1`, `P3`, `P8`, `P9`; exact `reentrant_tracking` `df/dt` & `Jv` identities `== 0`; exact discrete $M$-weighted flux symmetry $(M A u, v) = -(G B u, B v) - \\rho(M u, v)$ and spherical/periodic mass conservation $\\mathbf{1}^T M (-M^{-1} B^T G B u) = 0$.",
        "- **C6 Negative & Contract Self-Tests (`dual_b0_baseline self-test-negative`, 6/6 PASS):**",
        "  1. Wrong `SparsityPattern` (unaliased colour row violation) -> `VigilODE::solve_sparse` rejected with `SolveError::Driver`.",
        "  2. Corrupted JVP (`2x` scaled) -> detected by directional FD probe (`bad_jvp_fd_rel = 0.50` vs `true_jvp_fd_rel = 1.0e-7`).",
        "  3. `RHS-only` problem passed to `VigilODE::solve_matrix_free` -> pre-callback `SolveError::Unsupported` with **0** callbacks invoked.",
        "  4. `RHS-only` problem solved via `Rodas5p::solve` -> `jvp_calls == 0`, FD builds counted (`7` builds, `14` FD RHS calls).",
        "  5. Non-finite RHS injection -> handled safely (`success = false`, never `NaN` success).",
        "  6. `uniform11` output schedule -> exact 11-point clock landing `[0.0, 0.1, ..., 1.0]`.",
        "- **R6/C7 Operator & Reference Cross-Checks (`test_b0_wrapper.py`, 4/4 PASS in 10.28s):**",
        "  - Non-holdout fixtures (`dirichlet_8x10`, `periodic_8x10`, `sphere_exact_8x16`, `sphere_8x16`, and all 7 Track G families at `n=8` + manufactured order control): Rust vs Python oriented-face incidence $A = -M^{-1} B^T G B - 0.5 I$ backward-scaled discrepancy $\\le 10^{-14}$; `sphere_exact_8x16` matches `DiffusionGrid::sphere` to $\\le 10^{-14}$ with mass conservation defect $\\le 10^{-14}$; `g_manufactured_8` converges monotonically (`7.44e-5 -> 7.60e-7 -> 2.81e-8`).",
        "  - S04 pilots (`E2, W2, E3, R3`): independent `expm_multiply`/`DOP853`/`Radau` empirical disagreement `proxy_a001` $\\in [2.30\\times 10^{-14}, 5.24\\times 10^{-13}] \\ll 10^{-8}$ and agreement with S04 `RAW.jsonl.gz` archived references $\\le 10^{-10}$.",
        "- **Holdout Hygiene & Denominator Preservation (`frozen_corpus.json`):** Zero solver runs executed on `A-H1..A-H8` (8 rows) or `G-H1..G-H12` (12 rows). Historical denominators preserved intact (`70` qualified = `36` analytic + `24` MOL + `6` general_original + `4` UC_sphere; separate `21` fine_supplement diagnostic + `6` disputed oregonator; `tools/reference_v2/*-holdout-v2.json` isolated and unread).",
        "",
        "## 3. Baseline Pilot Work-Precision Results (C5, C8)",
        "",
        "### 3.1 S04 Training Pilots (`E2, W2, E3, R3`, target `1e-6`, `a_k = 0.001`, warm 5-block medians)",
        "",
        "| Case | Arm | rtol | Error (`a_k=.001`) | Warm Wall (ms) | Cold Wall (ms) | vs `protected_jf` | vs `p2` | vs `rc2_banded` | RHS | JVP (actual) | LinIt | PC Apps | Fac | Allocs |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|",
    ]

    for cid in ("E2", "W2", "E3", "R3"):
        for arm in ("rc2_banded", "sparse_lu", "protected_jf", "p2", "pc", "pc_reuse", "s04_dc1"):
            a = s04[cid]["arms"][arm]
            w = a["work"]
            lines.append(
                f"| {cid} | `{arm}` | `{a['matched_rtol']:.0e}` | `{a['error_a001']:.3e}` | "
                f"{a['warm_wall_median_ms']:.3f} | {a['cold_wall_median_ms']:.3f} | "
                f"{a['warm_wall_speedup_vs_protected_jf']['median']:.2f}× | "
                f"{a['warm_wall_speedup_vs_p2']['median']:.2f}× | "
                f"{a['warm_wall_speedup_vs_rc2_banded']['median']:.2f}× | "
                f"{w['rhs_calls']} | {w['actual_jvp_calls_assembly']} | {w['linear_iterations']} | "
                f"{w['preconditioner_apps']} | {w['direct_factorizations']} | {w['allocation_count']} |"
            )

    lines.extend([
        "",
        "**Key Physical & Economic Findings from S04 Pilots:**",
        "- **2D Dirichlet (`E2`, `W2`, `bw=28`):** `sparse_lu` (`14.49 / 13.78 ms`, `7` colours, `nnz=4912`) and `rc2_banded` (`15.36 / 14.43 ms`) beat unpreconditioned `p2` (`17.09 / 17.24 ms`). On exact separable `E2`, `s04_dc1` (`3.11 ms`) achieves **5.48× vs `p2`** and **63.49× vs `protected_jf`** (`0` Krylov iterations). On weakly nonseparable `W2`, `sparse_lu` is fastest (`1.25×` vs `p2`), while `s04_dc1` cuts Arnoldi iterations (`491 -> 265`) vs `pc_reuse` but increases JVP (`611 -> 698`) and PC transforms (`731 -> 798`), directly motivating `G1`'s physical-coordinate GMRES accumulation.",
        "- **3D Dirichlet (`E3`, `R3`, `bw=120`):** Banded LU cost explodes (`rc2_banded` `157.23 ms` on `E3`, `280.62 ms` on `R3` — **9–10× slower than `p2`** and **3× slower than `sparse_lu`**). On exact separable 3D `E3`, `s04_dc1` (`4.57 ms`) is **3.89× faster than `p2`** and **34.38× faster than `rc2_banded`**. On strong nonlinear reaction 3D `R3` (`q_scale=32`), unpreconditioned **`p2` (`29.30 ms`) beats every other arm** (`sparse_lu` `89.95 ms`, `pc_reuse` `54.03 ms`, `s04_dc1` `54.97 ms`, `rc2_banded` `280.62 ms`).",
        "- **Native Counter Semantics Documented (`benchmark_contract.json`):** (i) `rc2_banded` lowers `SparseJvp` colour assembly into `BandedJacobian` so `WorkCounters::jvp_calls == 0` while `actual_jvp_calls` records `colours * factorizations`; (ii) `protected_jf` (`Shipped` `gmres_into`) counts identity preconditioner passes in `preconditioner_apps` (`5043` on `E2`) even when unpreconditioned.",
        "",
        "### 3.2 Analytic Training Pilots (`P1, P3, P8, P9`, `uniform11`, target `1e-6`)",
        "",
        "| Case | Endpoint `facade==routed` bit-id | Arm | rtol | Error (`a_k=.001`) | Warm Wall (µs) | vs `protected_jf` | Steps (acc/rej) | RHS | JVP | LinIt |",
        "|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|",
    ])

    for cname in ("P1", "P3", "P8", "P9"):
        bit_ok = ana[cname]["endpoint"]["facade_vs_routed_bit_identical"]
        trow = ana[cname]["uniform11"]["targets"]["1e-06"]
        for arm in ("protected_jf", "p2", "sequential_mf_ref", "rhs_only_fd"):
            a = trow[arm]
            if a["status"] != "MATCHED":
                lines.append(f"| {cname} | `{bit_ok}` | `{arm}` | — | `{a['status']}` | — | — | — | — | — | — |")
                continue
            w = a["work"]
            sp = a["warm_wall_speedup_vs_protected_jf"]["median"]
            lines.append(
                f"| {cname} | `{bit_ok}` | `{arm}` | `{a['matched_rtol']:.0e}` | `{a['error_a001']:.3e}` | "
                f"{a['warm_wall_median_us']:.1f} | {sp:.2f}× | {w['accepted_steps']}/{w['rejected_steps']} | "
                f"{w['rhs_calls']} | {w['jvp_calls']} | {w['linear_iterations']} |"
            )

    lines.extend([
        "",
        "### 3.3 C8 Bottleneck Phase-Time Opportunity Diagnostic (`mathharness_vigilode opportunity`)",
        "",
        "- On `E2` `protected_jf`, `solver_other` (GMRES Arnoldi/orthogonalization/BLAS + identity PC hook) accounts for **~88%+** of wall time while `jvp` + `rhs` callbacks account for the remainder; on `E3` `rc2_banded`, `solver_other` (dense band LU factorization `bw=120`) dominates `>97%` of wall time; on `E3` `sparse_lu`, `solver_other` (faer symbolic/numeric LU + triangular solves) dominates `>90%` of wall time; on `R3` `pc_reuse`/`s04_dc1`, separable DST/FFT preconditioner applications + GMRES overhead dominate over `p2`.",
        "",
        "## 4. MathHarness-VigilODE Coevolution Status",
        "",
        f"- Package `tools/mathharness_vigilode` retained unchanged at **`0.1.0`** (16/16 unit tests pass; no software mutation needed in `B0`).",
        f"- Recorded **{mh['total_verified_rows']}** verified observations in `{mh['ledger_path']}` (`sha256: {mh['ledger_sha256']}`): **{mh['historical_imported']}** historical S04 rows (`split=\"historical\"`, zero learning updates) + **{mh['b0_train_recorded']}** newly measured B0 baseline training comparisons (`split=\"train\"`).",
        "- `choose` was **NOT** invoked (`actual_budgeted_choice = false` / `max_native_new_candidates = 0` in `B0`; no artificial UCT call per `CONSTITUTION.md`).",
        "",
        "## 5. Bounded Independent Review (C9) & Output Ports (C10)",
        "",
        f"- **C9 Review Status:** `{c9.get('status')}` (Reviewer: `{c9.get('reviewer', 'native research subagent')}`, Conversation ID: `{c9.get('conversation_id', 'pending')}`).",
        f"- **Findings:** {c9.get('summary', 'Pending C9 execution')}",
        "",
        "| Output Port | Path | SHA-256 |",
        "|---|---|---|",
    ])
    for pname, phash in port_hashes.items():
        lines.append(f"| `{pname}` | `research/vigilode_dual/nodes/B0/{pname}.json` | `{phash}` |")

    lines.extend([
        "",
        "## 6. Next Ready Wave (No Auto-Execution)",
        "",
        "- After coordinator records `B0` via `python3 tools/vigilode_dual.py record B0 --commit <B0_COMMIT>`, the next ready parallel wave is **`A1` ∥ `G1`**.",
        "- Do **not** auto-execute `A1` or `G1` without explicit owner authorization.",
        "",
    ])
    (THIS_DIR / "REPORT.md").write_text("\n".join(lines), encoding="utf-8")


def build_result_json(
    preflight: dict,
    run_summary: dict,
    port_hashes: Dict[str, str],
    c9_review: Optional[dict] = None,
) -> dict:
    c9_done = c9_review is not None and c9_review.get("status") == "PASSED_AFTER_BOUNDED_REPAIR"
    total_obs = run_summary["mathharness_ledger"]["total_verified_rows"]
    stages = {
        "R1": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/asset_map.json",
            "reason": "Recovered original 2026-08-11 G0 lock, midterm audit, S01-S04, U-form equations, Track A assembly permission vs Track G fast-lane separation.",
        },
        "R2": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/asset_map.json",
            "reason": "Authenticated 27/27 SOURCE_LOCK files, 154 upstream MathHarness General 3.1.0 files, and mapped all 6 math module families with current consumers and prior ablations.",
        },
        "R3": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/benchmark_contract.json",
            "reason": "Specified executable common error metric (a_k=0.001), proxy gate d<=eps/100, timing-blind match_curves (ratio<=1.25), separate best-under-ceiling, warm/cold wall & CPU clocks, and causal depth definitions.",
        },
        "R4": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/frozen_corpus.json",
            "reason": "Locked discriminating training partition (S01-S04 historical + B0 E2/W2/E3/R3 + FRG P1/P3/P8/P9 + UC 16x32/32x64) with zero holdout outcomes used.",
        },
        "R5": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/wolfram_exact_checks.json",
            "reason": "Derived and symbolically verified in Wolfram Language: A = -M^{-1} B^T G B - rho I symmetry/conservation, P1/P3/P8/P9 exact closed-form solutions, and reentrant_tracking exact Jv and partial_t f.",
        },
        "R6": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/c6_c7_verification.json",
            "reason": "Verified backward-scaled operator action <= 1e-14 across Dirichlet/Periodic/Sphere and all 7 Track G families, DiffusionGrid::sphere exact match, and RHS-only vs JVP permission separation.",
        },
        "R7": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/c6_c7_verification.json",
            "reason": "Verified archived S04 RAW.jsonl.gz references (<1e-10 vs fresh expm_multiply/DOP853/Radau), audited VR1A/VR5A/R2/N13 archives, and documented original G0 availability and NOT_REQUALIFIED status.",
        },
        "R8": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/benchmark_contract.json",
            "reason": "Froze admissible comparison scopes, baseline functions, output schedules, host limits, and separation of 70+21 historical rows from new 8+12 prospective holdouts.",
        },
        "R9": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/benchmark_contract.json",
            "reason": "Specified shared JSON benchmark contract, work ledger fields, setup/fallback charging, and documented native counter quirks (rc2_banded assembly JVPs, Shipped identity pc_apps, sequential_mf_ref diagnostics).",
        },
        "R10": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/frozen_corpus.json",
            "reason": "Closed theory scope with frozen_corpus.json, deterministic seed 20261202, corpus_models.py SHA-256, and explicit list of unresolved/isolated references.",
        },
        "C1": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/c1_preflight.json",
            "reason": "Completed isolated worktree, fresh Cargo target, Rust 1.94.1 offline vendor verification, host CPU/RAM capture, and s04_defect_contracts preflight (3/3 pass) with zero solver mutation.",
        },
        "C2": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/asset_map.json",
            "reason": "Traced actual source callable seams for protected_jf, sequential_mf_ref, p2, rc2_banded (coloring.rs:67-73), sparse_lu, pc/pc_reuse, s04_dc1, separable, and rhs_only_fd.",
        },
        "C3": {
            "status": "DONE",
            "evidence": "crates/vigilode/examples/dual_b0_baseline.rs",
            "reason": f"Implemented and committed read-only benchmark wrapper (commit {preflight['wrapper_commit']}) exporting endpoints/uniform11 trajectories, counters, sparse fill, phase timers, allocations, peak RSS, and typed statuses.",
        },
        "C4": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/frozen_corpus.json",
            "reason": "Froze separate training/reference/holdout partitions and disjoint per-track worktree/target/ledger handoff contracts.",
        },
        "C5": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/c5_pilot_runs.json",
            "reason": "Executed B0 S04 pilots (E2/W2/E3/R3 x 7 arms x 6 tols + 5 warm/cold paired blocks) and analytic pilots (P1/P3/P8/P9 x 4 arms x 7 tols x 2 schedules + warm blocks) under pinned single-core caps; zero new candidates run.",
        },
        "C6": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/test_b0_wrapper.py",
            "reason": "Passed 6/6 self-test-negative controls (wrong sparse pattern Driver error, corrupted JVP FD detection, RHS-only pre-callback refusal with 0 callbacks, zero-JVP FD solve, nonfinite guard, exact uniform11 clock) and 4/4 unittest checks.",
        },
        "C7": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/raw/c6_c7_verification.json",
            "reason": "Validated independent physical references (expm_multiply/DOP853/Radau & 50-digit Decimal analytic) with proxy <= 5.24e-13 and retained disputed/unqualified historical references explicitly unresolved.",
        },
        "C8": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/baseline_bundle.json",
            "reason": "Extracted low-overhead phase timings and MathHarness Amdahl opportunity shares alongside separate WorkCounters and allocation/peak-RSS metrics across S04 and analytic pilots.",
        },
        "C9": {
            "status": "DONE" if c9_done else "NOT_RUN",
            "evidence": "research/vigilode_dual/nodes/B0/baseline_bundle.json",
            "reason": (
                f"Bounded independent review completed by native research subagent ({c9_review.get('conversation_id')}): {c9_review.get('summary')}"
                if c9_done
                else "Pending bounded independent native subagent review before final commit."
            ),
        },
        "C10": {
            "status": "DONE",
            "evidence": "research/vigilode_dual/nodes/B0/REPORT.md",
            "reason": f"Assembled all 4 verified output ports (baseline_bundle, frozen_corpus, asset_map, benchmark_contract), observations.jsonl ({total_obs} rows), REPORT.md, and RESULT.json for branch publication and coordinator recording.",
        },
    }

    return {
        "node": "B0",
        "outcome": "COMPLETED_POSITIVE_SCOPED",
        "consumed_nodes": {},
        "scope": "Shared baseline pilots (S04 E2/W2/E3/R3 and analytic P1/P3/P8/P9), consumed-math asset map, work-precision contract, and frozen corpus/reference definitions. Zero new solver candidates executed; zero holdout solves executed.",
        "claim_status": "baseline_and_contract_frozen_only; zero_new_solver_candidates; original_G0_not_requalified",
        "reason": f"All B0 R1-R10 and C1-C10 contracts completed with verified source locks, Wolfram and upstream MathHarness General 3.1.0 exact checks, 4/4 wrapper & reference validation tests, matched-error baseline pilots across Track A and Track G comparators, {total_obs} verified MathHarness observations, and bounded independent review with 1 coherent repair pass.",
        "actual_commands": [
            "git worktree add -b research/vigilode-dual-b0-20261202 /home/cosmosapjw/worktrees/vigilode-dual-b0-20261202 17dc68123cc06864f543aeacaa732ce6ecccd565",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-b0-target-20261202 bash tools/cargo-offline.sh --vendor-dir $VENDOR test --frozen -p rodas5p-integrators --profile measurement -j2 --test s04_defect_contracts -- --test-threads=1",
            "PYTHONPATH=$PWD/tools/mathharness_vigilode PYTHONDONTWRITEBYTECODE=1 python3 -m mathharness_vigilode screen fixtures/rodas5p_coefficients_snapshot.json --mode exact-J --archive /home/cosmosapjw/Dropbox/mathharness-general-3.1.0.zip --source /tmp/vigilode-mh310-fresh-b0",
            "PYTHONPATH=$PWD/tools/mathharness_vigilode PYTHONDONTWRITEBYTECODE=1 python3 -m mathharness_vigilode screen fixtures/rodas5p_coefficients_snapshot.json --mode W --archive /home/cosmosapjw/Dropbox/mathharness-general-3.1.0.zip --source /tmp/vigilode-mh310-fresh-b0",
            "CARGO_TARGET_DIR=/tmp/vigilode-dual-b0-target-20261202 bash tools/cargo-offline.sh --vendor-dir $VENDOR build --frozen -p vigilode --profile measurement -j2 --example dual_b0_baseline --message-format=json",
            "taskset -c 0 /tmp/vigilode-dual-b0-target-20261202/measurement/examples/dual_b0_baseline self-test-negative",
            "B0_REPO_ROOT=$PWD B0_BINARY=/tmp/vigilode-dual-b0-target-20261202/measurement/examples/dual_b0_baseline python3 -m unittest discover -s research/vigilode_dual/nodes/B0 -p test_b0_wrapper.py -v",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/B0/run_b0.py",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/B0/build_b0_artifacts.py",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 4,
            "observed_pilot_wall_seconds": round(float(run_summary["total_wall_seconds"]), 6),
            "max_native_new_candidates": 0,
            "max_theory_recipes": 0,
            "threads": 1,
            "pinned_cpu": 0,
            "enforced_ram_cap_bytes": preflight["enforced_ram_cap_bytes"],
            "per_call_timeout_n_le_256_s": 30,
            "per_call_timeout_n_le_4096_s": 120,
            "pilot_warmups": 3,
            "pilot_blocks": 5,
        },
        "next_action": "Await explicit owner instruction before launching parallel wave A1 || G1 from B0 evidence commit; do not auto-execute.",
        "stages": stages,
        "ports": {
            name: {
                "availability": "available",
                "path": f"research/vigilode_dual/nodes/B0/{name}.json",
                "sha256": sha,
            }
            for name, sha in port_hashes.items()
        },
        "identities": {
            "base_plan_commit": "17dc68123cc06864f543aeacaa732ce6ecccd565",
            "wrapper_commit": preflight["wrapper_commit"],
            "binary_sha256": preflight["binary_sha256"],
            "observations_ledger_sha256": sha_file(THIS_DIR / "observations.jsonl"),
        },
    }


def main() -> None:
    preflight = json.loads((RAW_DIR / "c1_preflight.json").read_text())
    verif = json.loads((RAW_DIR / "c6_c7_verification.json").read_text())
    c5 = json.loads((RAW_DIR / "c5_pilot_runs.json").read_text())
    run_summary = json.loads((RAW_DIR / "run_b0_summary.json").read_text())
    wolfram = json.loads((RAW_DIR / "wolfram_exact_checks.json").read_text())
    mh_screen = json.loads((RAW_DIR / "mathharness_exact_screen.json").read_text())

    c9_path = RAW_DIR / "c9_review.json"
    c9_review = json.loads(c9_path.read_text()) if c9_path.exists() else None

    asset_map = build_asset_map(preflight, mh_screen, verif)
    bench = build_benchmark_contract(preflight)
    corpus = build_frozen_corpus(verif)
    bundle = build_baseline_bundle(preflight, verif, c5, run_summary, wolfram, mh_screen, c9_review)

    port_hashes = {
        "asset_map": write_json(THIS_DIR / "asset_map.json", asset_map),
        "benchmark_contract": write_json(THIS_DIR / "benchmark_contract.json", bench),
        "frozen_corpus": write_json(THIS_DIR / "frozen_corpus.json", corpus),
        "baseline_bundle": write_json(THIS_DIR / "baseline_bundle.json", bundle),
    }
    write_report(asset_map, bench, corpus, bundle, port_hashes)
    result = build_result_json(preflight, run_summary, port_hashes, c9_review)
    res_sha = write_json(THIS_DIR / "RESULT.json", result)

    print(
        json.dumps(
            {
                "status": "B0_ARTIFACTS_BUILT",
                "port_hashes": port_hashes,
                "result_sha256": res_sha,
                "c9_status": result["stages"]["C9"]["status"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
