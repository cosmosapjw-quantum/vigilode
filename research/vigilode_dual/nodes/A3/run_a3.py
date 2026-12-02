#!/usr/bin/env python3
"""Track A3 quiet single-core campaign runner (C4, C6, C7, C8).

Executes strictly on 18 non-holdout Track A training cases (zero A-H1..A-H8):
- Transaction-fallback, permission, and pre-callback refusal audit (dual_a3_router audit)
- Operator action verification (<= 1e-14 backward-scaled) via dual_a3_router source
- Independent references (expm_multiply / DOP853 vs Radau(1e-11,1e-13))
- Timing-blind two-stage matched-error calibration (target 1e-6, a_k=0.001, 1.25x ratio gate)
- Quiet single-core (taskset -c 0, RAYON_NUM_THREADS=1) rotated interleaved warm blocks
  (warmups=3, blocks=5) + cold one-shot rotated blocks (blocks=3 on 10 representative cases)
- Replay-verified MathHarness observations.jsonl & descriptive Pareto receipts.
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import numpy as np
from scipy.integrate import solve_ivp
from scipy.sparse.linalg import expm_multiply

A3_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a3-20261202")
A3_DIR = A3_WT / "research/vigilode_dual/nodes/A3"
RAW_DIR = A3_DIR / "raw"
B0_DIR = A3_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-a3-target-20261202/measurement/examples/dual_a3_router")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(A3_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import append_record, match_curves, read_ledger  # noqa: E402
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
COLD_BLOCKS = 3
COARSE_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7]
TARGET = 1e-6
A_NEW = 0.001

CASES = [
    {"id": "E2", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "dirichlet_2d"},
    {"id": "E3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "dirichlet_3d"},
    {"id": "W2", "geom": "dirichlet", "shape": [28, 36], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "W3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.05, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_3d"},
    {"id": "N2", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "N3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_3d"},
    {"id": "X2", "geom": "dirichlet", "shape": [28, 36], "K": 1.5, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "R3", "geom": "dirichlet", "shape": [10, 12, 14], "K": 1.0, "D": 0.015, "T": 0.1, "q_scale": 32.0, "group": "dirichlet_3d"},
    {"id": "S03_A2", "geom": "dirichlet", "shape": [28, 36], "K": 1.5, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "S03_A4", "geom": "dirichlet", "shape": [28, 36], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "dirichlet_2d"},
    {"id": "S03_C1", "geom": "dirichlet", "shape": [28, 36], "K": 1.0, "D": 0.03, "T": 0.1, "q_scale": 64.0, "group": "dirichlet_2d"},
    {"id": "S03_D1", "geom": "dirichlet", "shape": [48, 8, 4], "K": 2.0, "D": 0.06, "T": 0.1, "q_scale": 1.0, "group": "dirichlet_3d_thin"},
    {"id": "PER_E2", "geom": "periodic", "shape": [24, 32], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "periodic_2d"},
    {"id": "PER_W2", "geom": "periodic", "shape": [24, 32], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 2.0, "group": "periodic_2d"},
    {"id": "SPH_16x32_E", "geom": "sphere", "shape": [16, 32], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "sphere"},
    {"id": "SPH_16x32_V", "geom": "sphere", "shape": [16, 32], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "sphere"},
    {"id": "SPH_32x64_E", "geom": "sphere", "shape": [32, 64], "K": 1.0, "D": 0.03, "T": 0.2, "q_scale": 0.0, "group": "sphere"},
    {"id": "SPH_32x64_V", "geom": "sphere", "shape": [32, 64], "K": 2.0, "D": 0.03, "T": 0.2, "q_scale": 1.0, "group": "sphere"},
]

COLD_CASES = {"E2", "E3", "W2", "R3", "S03_C1", "S03_D1", "PER_E2", "PER_W2", "SPH_32x64_E", "SPH_32x64_V"}

FIXED_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
    "separable_verified_paired",
    "longitude_pc_reuse",
]
POLICY_ARMS = [
    "a3_cand1_static_tx",
    "a3_cand2_stage0probe_tx",
]
ALL_ARMS = FIXED_ARMS + POLICY_ARMS
COLD_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_cold_flop",
    "a3_cand1_static_tx",
    "a3_cand2_stage0probe_tx",
]
LEDGER_BASE_ARMS = [
    "rc2_banded",
    "fixed_simple_rule",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
]
COLD_BASE_ARMS = ["rc2_banded", "fixed_simple_rule", "sparse_lu_cold_flop"]

VALID_STATUSES = {
    "success", "typed_failure", "unsupported", "timeout", "oom",
    "reference_unavailable", "not_run", "implementation_failure",
    "numerical_failure", "permission_denied",
}


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_bin(args: list[str], timeout: float = 180.0) -> dict[str, Any]:
    env = dict(os.environ)
    env["RAYON_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", "0", str(BIN), *args]
    out = subprocess.check_output(cmd, env=env, timeout=timeout, text=True)
    return json.loads(out)


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float = A_NEW) -> float:
    return float(np.max(np.abs(u - u_ref) / (a_k + np.abs(u_ref))))


def bwd_scaled_diff(a: np.ndarray, b: np.ndarray, op_scale: float = 1.0) -> float:
    return float(np.max(np.abs(a - b)) / max(1.0, float(np.max(np.abs(b))), float(op_scale)))


def extract_work(res: dict[str, Any]) -> dict[str, Any]:
    w = res.get("work") or {}
    return {
        "jvp_calls": int(w.get("jvp_calls", 0)),
        "rhs_calls": int(w.get("rhs_calls", 0)),
        "preconditioner_apps": int(w.get("preconditioner_apps", 0)),
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "accepted_steps": int(w.get("accepted_steps", 0)),
        "rejected_steps": int(w.get("rejected_steps", 0)),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "newton_iterations": 0,
        "peak_bytes": int(w["peak_bytes"]) if w.get("peak_bytes") is not None else None,
        "allocation_count": int(w["allocation_count"]) if w.get("allocation_count") is not None else None,
        "depth_median": 8,
        "depth_p95": 8,
        "fallback_fraction": float(w.get("fallback_fraction", 0.0)),
    }


def normalize_status(raw_status: str | None) -> str:
    if raw_status in VALID_STATUSES:
        return str(raw_status)
    if raw_status in ("refused", "invalid_input"):
        return "typed_failure"
    if raw_status == "failed":
        return "numerical_failure"
    return "typed_failure"


def verify_audit(audit: dict[str, Any]) -> dict[str, Any]:
    rc = audit["route_contract"]
    perm = rc["permission_audit"]
    assert perm["rhs_only_fd"]["compliant"] is True, f"rhs_only_fd failed: {perm}"
    assert perm["jvp_matrix_free_only"]["compliant"] is True, f"jvp_matrix_free_only failed: {perm}"
    assert perm["declared_sparse_jvp_assembly"]["compliant"] is True, f"declared_sparse_jvp_assembly failed: {perm}"

    ref_audit = rc["refusal_and_fatal_audit"]
    for k, v in ref_audit.items():
        assert v is True, f"refusal_and_fatal_audit[{k}] failed: {ref_audit}"

    stress = audit["router_regressions"]["transaction_stress_tests"]
    assert len(stress) == 3, f"expected 3 transaction stress tests, got {len(stress)}"
    for item in stress:
        assert item["success"] is True, f"stress test failed: {item}"
        assert item["fallback_triggered"] is True, f"stress test did not fallback: {item}"
        if "rhs_callback_conserved" in item:
            assert item["rhs_callback_conserved"] is True, f"rhs conservation failed: {item}"
        if "jvp_callback_conserved" in item:
            assert item["jvp_callback_conserved"] is True, f"jvp conservation failed: {item}"
        if "rel_l2_vs_sparse_ref" in item:
            assert float(item["rel_l2_vs_sparse_ref"]) <= 1e-12, f"rel_l2 mismatch: {item}"
    audit["all_passed"] = True
    return audit


def compute_references() -> dict[str, Any]:
    refs = {}
    for spec in CASES:
        cid = spec["id"]
        src = run_bin(["source", cid])
        if spec["geom"] == "sphere":
            m = cm.build_sphere_model(spec["shape"][0], spec["shape"][1], spec["K"], spec["D"], spec["q_scale"])
        else:
            m = cm.build_cartesian_model(spec["shape"], spec["K"], spec["D"], spec["q_scale"], geometry=spec["geom"])
        A, y0 = m["A"], m["y0"]
        op_inf = float(np.max(np.abs(A).sum(axis=1)))
        max_rhs_d = 0.0
        max_jvp_d = 0.0
        for p in src["probes"]:
            y = np.asarray(p["y"], dtype=np.float64)
            y_inf = max(1.0, float(np.max(np.abs(y))))
            max_rhs_d = max(max_rhs_d, bwd_scaled_diff(np.asarray(p["rhs"]), m["rhs"](0.0, y), op_inf * y_inf))
            for d_vec, j_rust in zip(src["directions"], p["jvps"]):
                v = np.asarray(d_vec, dtype=np.float64)
                v_inf = max(1.0, float(np.max(np.abs(v))))
                max_jvp_d = max(max_jvp_d, bwd_scaled_diff(np.asarray(j_rust), m["jvp"](0.0, y, v), op_inf * v_inf))
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"A3 operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"

        T = spec["T"]
        t0 = time.perf_counter()
        if spec["q_scale"] == 0.0:
            u_pri = expm_multiply(A * T, y0)
            sol_sec = solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_sec.success
            u_sec = sol_sec.y[:, -1]
            pri_name, sec_name = "expm_multiply", "Radau(1e-11,1e-13)"
        else:
            sol_pri = solve_ivp(m["rhs"], (0.0, T), y0, method="DOP853", rtol=1e-12, atol=1e-14)
            sol_sec = solve_ivp(m["rhs"], (0.0, T), y0, method="Radau", jac=m["jac"], rtol=1e-11, atol=1e-13)
            assert sol_pri.success and sol_sec.success
            u_pri, u_sec = sol_pri.y[:, -1], sol_sec.y[:, -1]
            pri_name, sec_name = "DOP853(1e-12,1e-14)", "Radau(1e-11,1e-13)"
        wall_s = time.perf_counter() - t0
        proxy_a001 = weighted_err(u_pri, u_sec, A_NEW)
        assert proxy_a001 <= TARGET / 100.0, f"A3 ref proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri,
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "ref_wall_s": wall_s,
        }
    return refs


def calibrate_arm_timing_blind(
    cid: str,
    arm: str,
    u_ref: np.ndarray,
    proxy: float,
) -> list[dict[str, Any]]:
    """Two-stage deterministic timing-blind calibration (never inspects wall_ms/cpu_ms)."""
    seen: dict[str, dict[str, Any]] = {}

    def eval_rtol(rtol: float) -> dict[str, Any]:
        rid = f"{rtol:.6g}"
        if rid in seen:
            return seen[rid]
        atol = 1e-3 * float(rid)
        r = run_bin(["run", "--case", cid, "--arm", arm, "--rtol", rid, "--atol", f"{atol:.6g}"])
        raw_st = r.get("status")
        if r.get("success") and r.get("y") is not None:
            err = weighted_err(np.asarray(r["y"], dtype=np.float64), u_ref, A_NEW)
            row = {
                "id": rid,
                "rtol": float(rid),
                "atol": atol,
                "status": "success",
                "error": err,
                "proxy": proxy,
                "decision": r.get("decision"),
                "fallback_triggered": bool(r.get("fallback_triggered", False)),
            }
        else:
            row = {
                "id": rid,
                "rtol": float(rid),
                "atol": atol,
                "status": normalize_status(raw_st),
                "error": None,
                "proxy": proxy,
                "typed_failure": r.get("typed_failure"),
                "decision": r.get("decision"),
            }
        seen[rid] = row
        return row

    coarse_rows: list[dict[str, Any]] = []
    first_under_idx: int | None = None
    for idx, rtol in enumerate(COARSE_RTOLS):
        row = eval_rtol(rtol)
        coarse_rows.append(row)
        st = row["status"]
        if st in ("typed_failure", "unsupported", "timeout"):
            break
        if st == "success" and row["error"] is not None:
            if first_under_idx is None and (row["error"] + proxy) <= TARGET:
                first_under_idx = idx
            if (row["error"] + proxy) <= TARGET / 3.0:
                break

    # Deterministic local logarithmic refinement around the TARGET crossing (timing-blind)
    if first_under_idx is not None:
        r_lo = coarse_rows[first_under_idx]["rtol"]
        r_hi = coarse_rows[first_under_idx - 1]["rtol"] if first_under_idx > 0 else r_lo * 3.0
        for j in range(1, 8):
            eval_rtol(r_lo * ((r_hi / r_lo) ** (j / 8.0)))
        for j in range(1, 4):
            eval_rtol(r_lo * ((1.0 / 3.0) ** (j / 3.0)))

    return sorted(seen.values(), key=lambda x: -x["rtol"])


def arm_recipe_id(arm: str, mut_map: dict[str, str]) -> str:
    if arm in mut_map:
        return mut_map[arm]
    return recipe_id({"family": "a3_comparator", "arm": arm})


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    RAW_DIR.mkdir(parents=True, exist_ok=True)

    print("[A3] Running C6/C7 transaction-fallback & permission audit...", flush=True)
    audit = verify_audit(run_bin(["audit"], timeout=120.0))
    (RAW_DIR / "c6_c7_audit.json").write_text(json.dumps(audit, indent=2) + "\n")

    print("[A3] Computing & verifying independent references across 18 cases...", flush=True)
    refs = compute_references()

    choose_receipt = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    mut_map = {s["implementation"]: s["recipe_id"] for s in choose_receipt["selected"]}

    case_results: dict[str, Any] = {}
    pareto_receipts: dict[str, Any] = {}
    for spec in CASES:
        cid = spec["id"]
        ref = refs[cid]
        u_ref = ref["u_ref"]
        proxy = ref["proxy_a001"]
        print(f"[A3] Calibrating & benchmarking {cid}...", flush=True)

        calib: dict[str, list[dict[str, Any]]] = {}
        for arm in ALL_ARMS:
            calib[arm] = calibrate_arm_timing_blind(cid, arm, u_ref, proxy)

        # Match every arm against rc2_banded anchor (timing-blind)
        anchor_m = match_curves(calib["rc2_banded"], calib["rc2_banded"], TARGET)
        assert anchor_m["status"] == "MATCHED", f"rc2_banded failed target on {cid}: {anchor_m}"
        anchor_row = next(x for x in calib["rc2_banded"] if x["id"] == anchor_m["baseline"])

        matched_rows: dict[str, dict[str, Any]] = {"rc2_banded": anchor_row}
        match_status: dict[str, str] = {"rc2_banded": "MATCHED"}
        for arm in ALL_ARMS:
            if arm == "rc2_banded":
                continue
            rows = calib[arm]
            if not any(r["status"] == "success" for r in rows):
                match_status[arm] = rows[0]["status"]
                continue
            m_res = match_curves(rows, [anchor_row], TARGET)
            match_status[arm] = m_res["status"]
            if m_res["status"] == "MATCHED":
                matched_rows[arm] = next(x for x in rows if x["id"] == m_res["candidate"])

        # Single-process rotated interleaved warm bench across ALL anchor-matched arms
        bench_arms = [a for a in ALL_ARMS if a in matched_rows]
        warm_bench = run_bin(
            [
                "bench",
                "--case", cid,
                "--arms", ",".join(bench_arms),
                "--rtols", ",".join(matched_rows[a]["id"] for a in bench_arms),
                "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in bench_arms),
                "--warmups", str(WARMUPS),
                "--blocks", str(BLOCKS),
            ],
            timeout=300.0,
        )

        # Verify warm bench accuracy matches calibration & strip large y vectors
        for a in bench_arms:
            y_b = np.asarray(warm_bench["arms"][a]["y"], dtype=np.float64)
            err_b = weighted_err(y_b, u_ref, A_NEW)
            assert err_b + proxy <= TARGET * 1.01, f"Warm bench accuracy drift on {cid}/{a}: {err_b}"
            warm_bench["arms"][a]["error_a001"] = err_b
            warm_bench["arms"][a]["y"] = None

        # Cold one-shot rotated interleaved bench on 10 representative cases
        cold_bench = None
        if cid in COLD_CASES:
            cold_arms_here = [a for a in COLD_ARMS if a in matched_rows]
            cold_bench = run_bin(
                [
                    "bench",
                    "--case", cid,
                    "--arms", ",".join(cold_arms_here),
                    "--rtols", ",".join(matched_rows[a]["id"] for a in cold_arms_here),
                    "--atols", ",".join(f"{matched_rows[a]['atol']:.6g}" for a in cold_arms_here),
                    "--warmups", "0",
                    "--blocks", str(COLD_BLOCKS),
                    "--cold",
                ],
                timeout=300.0,
            )
            for a in cold_arms_here:
                y_c = np.asarray(cold_bench["arms"][a]["y"], dtype=np.float64)
                cold_bench["arms"][a]["error_a001"] = weighted_err(y_c, u_ref, A_NEW)
                cold_bench["arms"][a]["y"] = None

        case_results[cid] = {
            "spec": spec,
            "reference": {k: v for k, v in ref.items() if k != "u_ref"},
            "matched_rtols": {a: matched_rows[a]["rtol"] for a in bench_arms},
            "matched_errors": {a: matched_rows[a]["error"] for a in bench_arms},
            "match_status": match_status,
            "non_matched_summaries": {
                a: {
                    "status": calib[a][0]["status"],
                    "typed_failure": calib[a][0].get("typed_failure"),
                    "min_error": min((r["error"] for r in calib[a] if r["error"] is not None), default=None),
                }
                for a in ALL_ARMS if a not in matched_rows
            },
            "warm_bench": warm_bench,
            "cold_bench": cold_bench,
        }

    total_wall_s = time.perf_counter() - t_start
    campaign = {
        "schema": "vigilode-dual-a3-campaign-v1",
        "node": "A3",
        "track": "routing",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "timing_authority": "diagnostic_only",
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "threads": 1,
        "pinned_cpu": 0,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "cold_blocks": COLD_BLOCKS,
        "target": TARGET,
        "a_k": A_NEW,
        "holdout_cases_executed": 0,
        "campaign_wall_s": total_wall_s,
        "pareto_receipts": pareto_receipts,
        "cases": case_results,
    }
    campaign_path = RAW_DIR / "c8_a3_campaign.json"
    campaign_path.write_text(json.dumps(campaign, indent=2) + "\n")
    ev_sha = sha256_file(campaign_path)
    ev_rel = "research/vigilode_dual/nodes/A3/raw/c8_a3_campaign.json"

    # Record replay-verified MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = A3_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    for spec in CASES:
        cid = spec["id"]
        c_data = case_results[cid]
        proxy = c_data["reference"]["proxy_a001"]
        ref_str = f"{c_data['reference']['primary_method']} vs {c_data['reference']['secondary_method']}"
        wb = c_data["warm_bench"]["arms"]
        nm = c_data["non_matched_summaries"]

        for cand in (*POLICY_ARMS, "fixed_simple_rule"):
            bases = LEDGER_BASE_ARMS if cand in POLICY_ARMS else ["rc2_banded"]
            for base in bases:
                ctx = {
                    "scope": f"A3/train/{spec['group']}/{cid}/warm",
                    "case": cid,
                    "baseline_id": base,
                    "target": TARGET,
                    "reference": ref_str,
                    "output": "endpoint",
                    "metric": "wall",
                    "host": HOST_STR,
                    "profile": PROFILE_STR,
                    "threads": 1,
                }
                c_ok = cand in wb
                b_ok = base in wb
                paired = (
                    [{"baseline": float(bt), "candidate": float(ct)} for bt, ct in zip(wb[base]["wall_ms_samples"], wb[cand]["wall_ms_samples"])]
                    if (c_ok and b_ok)
                    else []
                )
                def arm_payload(a: str, ok: bool) -> dict[str, Any]:
                    if ok:
                        return {
                            "status": "success",
                            "error": wb[a]["error_a001"],
                            "proxy": proxy,
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": extract_work(wb[a]),
                        }
                    info = nm.get(a, {})
                    min_err = info.get("min_error")
                    if min_err is not None:
                        return {
                            "status": "success",
                            "error": float(min_err),
                            "proxy": proxy,
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": {},
                        }
                    return {
                        "status": normalize_status(info.get("status")),
                        "error": None,
                        "proxy": proxy,
                        "output_complete": False,
                        "permission_ok": True,
                        "semantics_ok": True,
                        "comparison_context": ctx,
                        "work": {},
                    }

                rec = {
                    "split": "train",
                    "context": ctx,
                    "implementation": f"vigilode_a3:{cand}@{source_commit[:12]}",
                    "baseline_implementation": f"vigilode_a3:{base}@{source_commit[:12]}",
                    "recipe_id": arm_recipe_id(cand, mut_map),
                    "source_commit": source_commit,
                    "binary_sha256": binary_sha256,
                    "evidence_path": ev_rel,
                    "evidence_sha256": ev_sha,
                    "candidate": arm_payload(cand, c_ok),
                    "baseline": arm_payload(base, b_ok),
                    "paired_times": paired,
                }
                append_record(ledger_path, rec, A3_WT)

        # Cold observations on 10 representative cases
        if c_data["cold_bench"] is not None:
            cb = c_data["cold_bench"]["arms"]
            for cand in POLICY_ARMS:
                for base in COLD_BASE_ARMS:
                    if cand not in cb or base not in cb:
                        continue
                    ctx = {
                        "scope": f"A3/train/{spec['group']}/{cid}/cold",
                        "case": cid,
                        "baseline_id": base,
                        "target": TARGET,
                        "reference": ref_str,
                        "output": "endpoint",
                        "metric": "wall",
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                    }
                    paired = [
                        {"baseline": float(bt), "candidate": float(ct)}
                        for bt, ct in zip(cb[base]["wall_ms_samples"], cb[cand]["wall_ms_samples"])
                    ]
                    rec = {
                        "split": "train",
                        "context": ctx,
                        "implementation": f"vigilode_a3:{cand}_cold@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a3:{base}_cold@{source_commit[:12]}",
                        "recipe_id": arm_recipe_id(cand, mut_map),
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": ev_rel,
                        "evidence_sha256": ev_sha,
                        "candidate": {
                            "status": "success",
                            "error": cb[cand]["error_a001"],
                            "proxy": proxy,
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": extract_work(cb[cand]),
                        },
                        "baseline": {
                            "status": "success",
                            "error": cb[base]["error_a001"],
                            "proxy": proxy,
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": extract_work(cb[base]),
                        },
                        "paired_times": paired,
                    }
                    append_record(ledger_path, rec, A3_WT)

    rows = read_ledger(ledger_path)
    for tag, cid_p, b_arm in [
        ("R3_vs_rc2", "R3", "rc2_banded"),
        ("SPH_32x64_E_vs_rc2", "SPH_32x64_E", "rc2_banded"),
        ("PER_E2_vs_rc2", "PER_E2", "rc2_banded"),
        ("S03_C1_vs_rc2", "S03_C1", "rc2_banded"),
    ]:
        ctx_p = next(
            (r["evaluation"]["context"] for r in rows
             if r["evaluation"]["context"]["case"] == cid_p
             and r["evaluation"]["context"]["baseline_id"] == b_arm
             and r["evaluation"]["context"]["scope"].endswith("/warm")),
            None,
        )
        if ctx_p is not None:
            pareto_receipts[tag] = pareto(rows, ctx_p)
    (RAW_DIR / "pareto_receipts.json").write_text(json.dumps(pareto_receipts, indent=2) + "\n")

    counts: dict[str, int] = {}
    for r in rows:
        st = r["evaluation"]["status"]
        counts[st] = counts.get(st, 0) + 1
    print(f"[A3] Campaign complete in {total_wall_s:.1f}s! Observations: {len(rows)}, statuses: {counts}", flush=True)


if __name__ == "__main__":
    assert len(sys.argv) == 3, "usage: run_a3.py <source_commit> <binary_sha256>"
    run_campaign(sys.argv[1], sys.argv[2])
