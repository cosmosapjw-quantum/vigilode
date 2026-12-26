"""Native Rust candidate evaluation runner (`autosim_evolution_bench --eval-candidate`).

Runs the compiled Rust measurement binary under explicit timeouts, separating budget
exhaustion, timeout, panic, OOM, mathematical-screen rejection, and numerical failure,
and enforces hard gates before assigning any speed/efficiency metrics.
"""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path
import subprocess
from typing import Any

from .canonicalize import candidate_id, job_id, sha256_obj
from .candidate import validate_candidate_dict
from .binding import check_response, expected_cells, unbound_axes
from .exact_screen import screen_w_method_exact
from .stability import certify_rational_stability


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def build_eval_request(spec: dict[str, Any], rtols: list[float] | None = None) -> dict[str, Any]:
    """Translate a 24-axis CandidateSpec dict into the JSON payload accepted by
    `autosim_evolution_bench --eval-candidate`."""
    cid = spec.get("candidate_id") or candidate_id(spec)
    proj = spec.get("projection", {})
    corr = spec.get("correction", {})
    pc = spec.get("preconditioner", {})
    ls = spec.get("linear_solver", {})
    est = spec.get("estimator", {})
    imp = spec.get("implicit_tableau", {})
    gate = proj.get("contraction_gate", 0.5)
    if gate == "INACTIVE_POLY1":
        gate = 0.5
    cos = proj.get("min_projection_cosine", 0.25)
    if cos == "INACTIVE_PROJ0":
        cos = 0.0
    return {
        "candidate_id": cid,
        "mode": spec["mode"],
        "family": spec["stage_family"],
        "projection_dim": int(proj.get("projection_dim", 10)),
        "min_projection_cosine": float(cos),
        "max_basis_amplification": float(corr.get("max_basis_amplification", 128.0)),
        "transpose_adaptive_tol": bool(corr.get("transpose_adaptive_tol", False)),
        "stage_safety": float(corr.get("stage_safety", 1e-4)),
        "poly_degree": int(proj.get("poly_degree", 1)),
        "contraction_gate": float(gate),
        "exact_exit": bool(pc.get("exact_exit", False)),
        "restart_cap": int(ls.get("restart_cap", 16)),
        "use_preconditioner": bool(pc.get("enabled", True)),
        "strict_residual_accounting": bool(est.get("strict_residual_accounting", False)),
        "tight_g3_rtol_guard": float(corr.get("tight_g3_rtol_guard", 1e-7)),
        "stiffly_accurate_dae_projection": bool(imp.get("stiffly_accurate_dae_projection", True)),
        "broken_scalar_split": bool(imp.get("broken_scalar_split", False)),
        "rtols": rtols or [1e-4, 1e-6, 1e-8],
    }


def suite_digest(spec, rtols=None):
    family = spec.get("stage_family")
    return sha256_obj({"family": family, "cells": expected_cells(family, rtols or [1e-4, 1e-6, 1e-8]),
                       "contract": "v3_fixed_suite"})


def evaluate_candidate_full(
    spec: dict[str, Any],
    *,
    bench_bin: Path,
    evaluator_version: str,
    execution_route: str,
    source_sha: str,
    rustc_version: str,
    cpu_id: str = "unpinned",
    rtols: list[float] | None = None,
    timeout_s: int = 45,
    alloc_bytes_lookup: dict[str, int] | None = None,
    allow_native: bool = True,
    campaign_binary_sha: str | None = None,
) -> dict[str, Any]:
    """Run the mandatory ordered pipeline from §6:
    Type check -> Contract check -> Exact algebra screen -> Stability screen ->
    Native Rust execution -> Hard-gate classification -> 13-objective summary."""
    cid = spec.get("candidate_id") or candidate_id(spec)
    binary_sha = campaign_binary_sha or file_sha256(bench_bin)
    suite_sha = suite_digest(spec, rtols)
    binding = {
        "binary_sha": binary_sha, "suite_sha": suite_sha, "native_launched": False,
        "source_sha": source_sha, "rustc_version": rustc_version, "cpu_id": cpu_id,
        "evaluator_version": evaluator_version, "execution_route": execution_route,
    }
    jid = sha256_obj({"rustc": rustc_version, "job": job_id(
        cid, evaluator_version, execution_route, source_sha, binary_sha, suite_sha, cpu_id, int(spec.get("seed", 0))
    )})

    # 1. Type & contract check
    ok_schema, schema_errors = validate_candidate_dict(spec)
    if ok_schema and cid != candidate_id(spec):
        ok_schema = False
        schema_errors.append("candidate_id mismatch")
    if not ok_schema:
        return {
            **binding,
            "job_id": jid,
            "candidate_id": cid,
            "disposition": "TYPE_REJECTED",
            "stage": "schema_type_check",
            "reason_code": "SCHEMA_VIOLATION",
            "false_success": False,
            "passed_hard_gates": False,
            "exact_screen": None,
            "stability": None,
            "metrics": {},
            "raw": {"errors": schema_errors},
        }

    # 2. Exact algebra & stability screening for Discovery / exact-coefficient candidates
    exact_res = None
    stab_res = None
    ec = spec.get("exact_coefficients")
    if isinstance(ec, dict) and ec:
        exact_res = screen_w_method_exact(ec)
        stab_res = certify_rational_stability(ec)
        if not exact_res["passed"]:
            return {
                **binding,
                "job_id": jid,
                "candidate_id": cid,
                "disposition": "EXACT_ALGEBRA_REJECTED",
                "stage": "AS_G0_G2_exact_screen",
                "reason_code": "ORDER_OR_NONCOMMUTING_DEFECT",
                "false_success": False,
                "passed_hard_gates": False,
                "exact_screen": exact_res,
                "stability": stab_res,
                "metrics": {},
                "raw": {"exact_screen": exact_res, "stability": stab_res},
            }
        # Require A+L stability for stiff implicit Discovery methods (gamma > 0)
        if spec["stage_family"] in ("F02_Kutta38RosW43L", "F03_RosImex43LStableSA") and not stab_res.get("l_stable_proved"):
            return {
                **binding,
                "job_id": jid,
                "candidate_id": cid,
                "disposition": "STABILITY_REJECTED",
                "stage": "AS_G3_stability_screen",
                "reason_code": "NOT_L_STABLE",
                "false_success": False,
                "passed_hard_gates": False,
                "exact_screen": exact_res,
                "stability": stab_res,
                "metrics": {},
                "raw": {"exact_screen": exact_res, "stability": stab_res},
            }

    def refused(reason, disposition, detail):
        return {
            **binding, "job_id": jid, "candidate_id": cid, "stage": "native_binding",
            "disposition": disposition, "reason_code": reason, "false_success": False,
            "passed_hard_gates": False, "exact_screen": exact_res, "stability": stab_res,
            "metrics": {}, "raw": {"detail": detail},
        }

    unsupported = unbound_axes(spec)
    if unsupported:
        return refused("UNSUPPORTED_VARIANT", "UNBOUND", unsupported)
    if not allow_native:
        return refused("NATIVE_BUDGET_REACHED", "BUDGET_CAPPED", None)

    if campaign_binary_sha and file_sha256(bench_bin) != binary_sha:
        return refused("BINARY_CHANGED", "EXECUTION_FAILURE", None)

    # 3. Native Rust execution
    req = build_eval_request(spec, rtols=rtols)
    try:
        proc = subprocess.run(
            [str(bench_bin), "--eval-candidate", json.dumps(req)],
            capture_output=True,
            text=True,
            timeout=timeout_s,
        )
        binding["native_launched"] = True
    except OSError as exc:
        return refused("LAUNCH_ERROR", "EXECUTION_FAILURE", str(exc))
    except subprocess.TimeoutExpired:
        binding["native_launched"] = True
        return {
            **binding,
            "job_id": jid,
            "candidate_id": cid,
            "disposition": "TIMEOUT",
            "stage": "native_exec",
            "reason_code": "WALL_TIMEOUT",
            "false_success": False,
            "passed_hard_gates": False,
            "exact_screen": exact_res,
            "stability": stab_res,
            "metrics": {},
            "raw": {"timeout_s": timeout_s},
        }

    if proc.returncode != 0:
        reason = "OOM_SIGNAL" if proc.returncode in (-9, 137) else "RUST_PANIC_OR_EXIT"
        return {
            **binding,
            "job_id": jid,
            "candidate_id": cid,
            "disposition": "EXECUTION_FAILURE",
            "stage": "native_exec",
            "reason_code": reason,
            "false_success": False,
            "passed_hard_gates": False,
            "exact_screen": exact_res,
            "stability": stab_res,
            "metrics": {},
            "raw": {"returncode": proc.returncode, "stderr": proc.stderr[-1200:]},
        }

    try:
        raw = json.loads(proc.stdout)
        check_response(req, raw)
    except (ValueError, TypeError, KeyError, OverflowError) as exc:
        return refused("INCOMPLETE_OR_INVALID_RESPONSE", "EXECUTION_FAILURE", str(exc))
    if file_sha256(bench_bin) != binary_sha:
        return refused("BINARY_CHANGED", "EXECUTION_FAILURE", None)
    raw["request_sha"] = sha256_obj({k: v for k, v in req.items() if k != "candidate_id"})
    raw["binding"] = "fixed_family_request"
    raw["binary_sha"] = binary_sha
    raw["suite_sha"] = suite_sha
    cases = raw.get("cases", [])
    false_success_total = int(raw.get("false_success_total", 0))

    # Hard gates differ by evaluator_version so 2x2 coevolution (`v1` vs `v2`) is genuinely measurable!
    all_ok = all(bool(c.get("success", False)) for c in cases) and len(cases) > 0
    max_end = max((float(c["endpoint_error"]) for c in cases), default=1e30)
    max_peak = max((float(c["peak_error"]) for c in cases), default=1e30)
    dense_vals = [float(c["dense_error"]) for c in cases if c.get("dense_error") is not None]
    max_dense = max(dense_vals) if dense_vals else None
    max_constr = max((float(c["constraint_defect"]) for c in cases), default=0.0)
    max_inv = max((float(c["invariant_drift"]) for c in cases), default=0.0)
    max_pos = max((float(c["positivity_violation"]) for c in cases), default=0.0)
    total_wall = sum(float(c["wall_seconds"]) for c in cases)
    total_jvp = sum(int(c["jvp_calls"]) for c in cases)
    total_rhs = sum(int(c["rhs_calls"]) for c in cases)
    total_lin = sum(int(c["linear_solves"]) for c in cases)
    total_pc = sum(int(c["pc_apps"]) for c in cases)
    total_rej = sum(int(c["rejected_steps"]) for c in cases)

    # Strict pointwise ODE tolerance 25 * rtol and DAE constraint <= 1e-10
    # (for F03 SA projection) AND finite outputs AND 0 false success.
    pointwise_fail_cells = []
    for c in cases:
        rt = float(c["rtol"])
        err = float(c["endpoint_error"])
        if not math.isfinite(err):
            pointwise_fail_cells.append(c["case_id"])
            continue
        if rt > 0.0 and c["category"] not in ("index1_dae", "spatial_r2_sphere"):
            tol_bound = 25.0 * rt if evaluator_version != "v1_naive_jvp_aggregate" else 1000.0 * rt
            if err > max(tol_bound, 5e-6 if rt >= 1e-4 else 25.0 * rt):
                pointwise_fail_cells.append(f"{c['case_id']}@{rt:g}")
        if c["category"] == "index1_dae" and evaluator_version != "v1_naive_jvp_aggregate":
            if float(c["constraint_defect"]) > 1e-10:
                pointwise_fail_cells.append(f"{c['case_id']}_dae_constraint")

    if evaluator_version == "v1_naive_jvp_aggregate":
        # Older naive evaluator only checks `all_ok` and loose mean error (used in 2x2 coevolution!)
        passed_gates = bool(all_ok and false_success_total == 0 and math.isfinite(max_end))
    else:
        passed_gates = bool(
            all_ok
            and false_success_total == 0
            and len(pointwise_fail_cells) == 0
            and max_inv <= 1e-11
            and max_pos <= 1e-12
        )

    alloc_measured = alloc_bytes_lookup is not None and spec["stage_family"] in alloc_bytes_lookup
    steady_alloc_measured = int(alloc_bytes_lookup[spec["stage_family"]]) if alloc_measured and alloc_bytes_lookup is not None else None


    metrics = {
        "fixed_suite_wall_seconds": total_wall,
        "matched_error_wall_seconds": None,
        "cost_basis": "fixed_suite",
        "native_request_sha": raw["request_sha"],
        "endpoint_error": max_end,
        "peak_error": max_peak,
        "dense_error": max_dense,
        "constraint_defect": max_constr,
        "invariant_drift": max_inv,
        "positivity_violation": max_pos,
        "worst_block_ratio": None,
        "jvp_calls": total_jvp,
        "rhs_calls": total_rhs,
        "linear_solves": total_lin,
        "pc_apps": total_pc,
        "rejected_steps": total_rej,
        "steady_alloc_bytes": None,
        "steady_alloc_measured": False,
        "steady_alloc_bytes_measured": None,
        "family_alloc_reference_bytes": steady_alloc_measured,
        "fallback_fraction": None,
        "pointwise_fail_count": len(pointwise_fail_cells),
        "pointwise_fail_cells": pointwise_fail_cells,
        "cases_evaluated": len(cases),
    }

    disposition = "ADMITTED" if passed_gates else ("FALSE_SUCCESS_REJECTED" if false_success_total > 0 else "NUMERICAL_FAILURE")
    return {
        **binding,
        "job_id": jid,
        "candidate_id": cid,
        "disposition": disposition,
        "stage": "hard_gate_eval",
        "reason_code": "OK" if passed_gates else ("FALSE_SUCCESS" if false_success_total > 0 else "POINTWISE_OR_TOLERANCE_FAIL"),
        "false_success": false_success_total > 0,
        "passed_hard_gates": passed_gates,
        "exact_screen": exact_res,
        "stability": stab_res,
        "metrics": metrics,
        "raw": raw,
    }
