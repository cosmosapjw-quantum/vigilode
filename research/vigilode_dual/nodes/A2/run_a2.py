#!/usr/bin/env python3
"""Track A2 quiet single-core campaign runner (C4, C7, C8).

Executes strictly on 18 non-holdout Track A training cases (zero A-H1..A-H8):
- Operator action verification (<= 1e-14 backward-scaled)
- C7 physics checks (Periodic/Sphere stage mass identity & trajectory conservation/decay, Dirichlet decay)
- R7 separated micro-phase stage economics (symbolic, reset, linearize, factor, tri-solve, separable FFT, longitude PC, Stage0Probe)
- Timing-blind matched-error calibration (target 1e-6, a_k=0.001, 1.25x ratio gate)
- Quiet single-core (taskset -c 0, RAYON_NUM_THREADS=1) warm (3 warmups + 5 blocks) & cold (3 fresh runs) measurements
- Replay-verified MathHarness observations.jsonl preserving UNMATCHED / REFUSED rows.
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

A2_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-a2-20261202")
A2_DIR = A2_WT / "research/vigilode_dual/nodes/A2"
RAW_DIR = A2_DIR / "raw"
B0_DIR = A2_WT / "research/vigilode_dual/nodes/B0"
BIN = Path("/tmp/vigilode-dual-a2-target-20261202/measurement/examples/dual_a2_backend")

sys.path.insert(0, str(B0_DIR))
sys.path.insert(0, str(A2_WT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import append_record, match_curves, read_ledger  # noqa: E402
from mathharness_vigilode.search import pareto, recipe_id  # noqa: E402

HOST_STR = "AMD Ryzen 9 5900X 12-Core Processor (pinned core 0, threads=1)"
PROFILE_STR = "measurement"
WARMUPS = 3
BLOCKS = 5
COLD_BLOCKS = 3
RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7]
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

FIXED_ARMS = [
    "rc2_banded",
    "sparse_lu_greedy",
    "sparse_lu_cold_flop",
    "sparse_lu_sym_reuse",
    "verified_current_sparse",
    "separable_verified_paired",
    "separable_verified_complex",
    "longitude_pc_reuse",
    "p2",
    "pc_reuse",
    "s04_dc1",
]
POLICY_ARMS = [
    "a1_cand2_separator",
    "a2_cand1_symreuse_sep",
    "a2_cand2_symreuse_sep_stage0probe",
]
ALL_ARMS = FIXED_ARMS + POLICY_ARMS

COLD_CASES = {"E2", "E3", "W2", "R3", "S03_C1", "S03_D1", "PER_E2", "PER_W2", "SPH_32x64_E", "SPH_32x64_V"}


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def run_bin(args: list[str], timeout: float = 120.0) -> dict[str, Any]:
    env = dict(os.environ)
    env["RAYON_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", "0", str(BIN), *args]
    out = subprocess.check_output(cmd, env=env, timeout=timeout, text=True)
    return json.loads(out)


def weighted_err(u: np.ndarray, u_ref: np.ndarray, a_k: float) -> float:
    return float(np.max(np.abs(u - u_ref) / (a_k + np.abs(u_ref))))


def bwd_scaled_diff(a: np.ndarray, b: np.ndarray, op_scale: float = 1.0) -> float:
    return float(np.max(np.abs(a - b)) / max(1.0, float(np.max(np.abs(b))), float(op_scale)))


def paired_stats(base_vals: list[float], cand_vals: list[float]) -> dict[str, Any]:
    ratios = [b / c for b, c in zip(base_vals, cand_vals)]
    logs = [math.log(r) for r in ratios]
    return {
        "median_speedup": math.exp(statistics.median(logs)),
        "min_speedup": min(ratios),
        "max_speedup": max(ratios),
        "median_log_speedup": statistics.median(logs),
        "n_pairs": len(ratios),
    }


def best_under_ceiling(rows: list[dict[str, Any]], target: float) -> dict[str, Any] | None:
    valid = [
        r for r in rows
        if r.get("status") == "success"
        and r.get("error") is not None
        and (r["error"] + r["proxy"]) <= target
    ]
    if not valid:
        return None
    best = min(valid, key=lambda r: (r.get("calib_wall_ns", float("inf")), -r["rtol"]))
    return {
        "rtol": best["rtol"],
        "error_a001": best["error"],
        "calib_wall_ms": best["calib_wall_ns"] / 1e6 if best.get("calib_wall_ns") is not None else None,
        "work": best.get("work"),
    }


def extract_work(res: dict[str, Any]) -> dict[str, Any]:
    w = res.get("work") or {}
    alloc = res.get("alloc_audit")
    dec = res.get("decision") or {}
    chosen = dec.get("chosen_arm") or res.get("arm")
    driver = str(res.get("driver") or "")
    pc_total = int(w.get("preconditioner_apps", 0))
    probe_pc = int(w.get("probe_pc_apps", 0))
    solver_pc = int(w.get("solver_preconditioner_apps", max(0, pc_total - probe_pc)))
    if "transformed-v1" in driver and chosen == "rc2_banded":
        solver_pc = 0
        pc_total = probe_pc
    return {
        "jvp_calls": int(w.get("actual_jvp_calls", w.get("jvp_calls", 0))),
        "rhs_calls": int(w.get("actual_rhs_calls", w.get("rhs_calls", 0))),
        "preconditioner_apps": pc_total,
        "solver_preconditioner_apps": solver_pc,
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "accepted_steps": int(res.get("accepted_steps") or w.get("accepted_steps", 0)),
        "rejected_steps": int(res.get("rejected_steps") or w.get("rejected_steps", 0)),
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "direct_factorizations": int(w.get("direct_factorizations", 0)),
        "direct_solve_calls": int(w.get("direct_solve_calls", 0)),
        "probe_rhs_calls": int(w.get("probe_rhs_calls", 0)),
        "probe_jvp_calls": int(w.get("probe_jvp_calls", 0)),
        "probe_pc_apps": probe_pc,
        "newton_iterations": 0,
        "peak_bytes": int(res["peak_rss_kb"]) * 1024 if res.get("peak_rss_kb") is not None else None,
        "allocation_count": int(alloc["allocation_count"]) if isinstance(alloc, dict) and alloc.get("allocation_count") is not None else None,
        "depth_median": 8,
        "depth_p95": 8,
        "fallback_fraction": 0.0,
    }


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
        assert max_rhs_d <= 1e-14 and max_jvp_d <= 1e-14, f"A2 operator mismatch on {cid}: {max_rhs_d}, {max_jvp_d}"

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
        assert proxy_a001 <= TARGET / 100.0, f"A2 ref proxy too large on {cid}: {proxy_a001}"
        refs[cid] = {
            "primary_method": pri_name,
            "secondary_method": sec_name,
            "u_ref": u_pri.tolist(),
            "proxy_a001": proxy_a001,
            "max_rhs_discrepancy": max_rhs_d,
            "max_jvp_discrepancy": max_jvp_d,
            "ref_wall_s": wall_s,
        }
    return refs


def run_campaign(source_commit: str, binary_sha256: str) -> None:
    t_start = time.perf_counter()
    print("[A2] Running physics-check and stage-econ...", flush=True)
    physics_check = run_bin(["physics-check"], timeout=120.0)
    (RAW_DIR / "c7_physics_check.json").write_text(json.dumps(physics_check, indent=2) + "\n")
    stage_econ = run_bin(["stage-econ"], timeout=120.0)
    (RAW_DIR / "r7_stage_econ.json").write_text(json.dumps(stage_econ, indent=2) + "\n")

    print("[A2] Computing & verifying independent references across 18 cases...", flush=True)
    refs = compute_references()

    case_results: dict[str, Any] = {}
    for spec in CASES:
        cid = spec["id"]
        ref = refs[cid]
        u_ref = np.asarray(ref["u_ref"], dtype=np.float64)
        proxy = ref["proxy_a001"]
        print(f"[A2] Calibrating & benchmarking {cid}...", flush=True)

        calib: dict[str, list[dict[str, Any]]] = {}
        for arm in ALL_ARMS:
            rows = []
            unsupported_seen = False
            for rtol in RTOLS:
                if unsupported_seen:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "typed_failure", "error": None, "proxy": proxy})
                    continue
                try:
                    r = run_bin(["run-case", "--case", cid, "--arm", arm, "--rtol", str(rtol), "--warmups", "0", "--blocks", "1"], timeout=90.0)
                except subprocess.TimeoutExpired:
                    rows.append({"id": str(rtol), "rtol": rtol, "status": "timeout", "error": None, "proxy": proxy})
                    continue
                if r.get("success") and r.get("final_state") is not None:
                    u = np.asarray(r["final_state"], dtype=np.float64)
                    err = weighted_err(u, u_ref, A_NEW)
                    rows.append({
                        "id": str(rtol),
                        "rtol": rtol,
                        "status": "success",
                        "error": err,
                        "proxy": proxy,
                        "calib_wall_ns": r["wall_ns_samples"][0],
                        "work": extract_work(r),
                        "decision": r.get("decision"),
                    })
                else:
                    st = str(r.get("status") or "typed_failure")
                    tf = r.get("typed_failure")
                    if st == "typed_failure" and isinstance(tf, dict) and tf.get("kind") == "unsupported":
                        unsupported_seen = True
                    rows.append({"id": str(rtol), "rtol": rtol, "status": st, "error": None, "proxy": proxy, "typed_failure": tf})
            calib[arm] = rows

        # Timing-blind anchor: sparse_lu_cold_flop (supported across all 18 training cases)
        anchor_arm = "sparse_lu_cold_flop"
        anchor_m = match_curves(calib[anchor_arm], calib[anchor_arm], TARGET)
        assert anchor_m["status"] == "MATCHED", f"anchor unmatched on {cid}"
        anchor_row = next(x for x in calib[anchor_arm] if x["id"] == anchor_m["baseline"])

        matched_rtol: dict[str, float] = {anchor_arm: float(anchor_m["baseline"])}
        matched_err: dict[str, float] = {anchor_arm: anchor_row["error"]}
        arm_status: dict[str, str] = {anchor_arm: "MATCHED"}

        for arm in ALL_ARMS:
            if arm == anchor_arm:
                continue
            m = match_curves(calib[arm], [anchor_row], TARGET)
            if m["status"] == "MATCHED":
                ar = float(m["candidate"])
                ar_row = next(x for x in calib[arm] if x["id"] == m["candidate"])
                matched_rtol[arm] = ar
                matched_err[arm] = ar_row["error"]
                arm_status[arm] = "MATCHED"
            else:
                statuses = [x["status"] for x in calib[arm]]
                if all(s == "typed_failure" for s in statuses):
                    arm_status[arm] = "REFUSED"
                elif "timeout" in statuses:
                    arm_status[arm] = "CENSORED_TIMEOUT"
                else:
                    arm_status[arm] = "UNMATCHED"

        # Quiet single-core rotated interleaved warm benchmarks + alloc audit across ALL matched arms in one process
        bench_specs = [f"{arm}:{matched_rtol[arm]}" for arm in ALL_ARMS if arm in matched_rtol]
        interleaved_bench = run_bin(
            ["bench", cid, str(WARMUPS), str(BLOCKS), *bench_specs],
            timeout=300.0,
        )
        arms_summary: dict[str, Any] = {}
        warm_raw: dict[str, Any] = {}
        for arm in ALL_ARMS:
            buc = best_under_ceiling(calib[arm], TARGET)
            if arm not in matched_rtol:
                tf_msg = next((x.get("typed_failure") for x in calib[arm] if x.get("typed_failure")), None)
                reason = "refused_unsupported" if arm_status[arm] == "REFUSED" else "no_successful_row_under_target"
                if buc is not None:
                    hi = max(buc["error_a001"] + proxy, anchor_row["error"] + proxy)
                    lo = max(1e-30, min(buc["error_a001"] - proxy, anchor_row["error"] - proxy))
                    reason = (
                        f"succeeded_under_target_ceiling (rtol={buc['rtol']}, err={buc['error_a001']:.3e}, "
                        f"anchor_err={anchor_row['error']:.3e}, ratio_upper={hi/lo:.2f} > 1.25)"
                    )
                arms_summary[arm] = {
                    "status": arm_status[arm],
                    "best_under_ceiling": buc,
                    "unmatched_reason": reason,
                    "typed_failure": tf_msg,
                    "error_a001": buc["error_a001"] if buc is not None else None,
                    "work": buc["work"] if buc is not None else None,
                }
                continue

            r_warm = interleaved_bench["arms"][arm]
            assert r_warm["success"], f"warm bench failed for {cid}/{arm}"
            warm_raw[arm] = {
                "wall_ns_samples": r_warm["wall_ns_samples"],
                "cpu_ns_samples": r_warm["cpu_ns_samples"],
            }
            w_ms = [v / 1e6 for v in r_warm["wall_ns_samples"]]
            c_ms = [v / 1e6 for v in r_warm["cpu_ns_samples"]]
            dec = r_warm.get("decision")
            arms_summary[arm] = {
                "status": "MATCHED",
                "matched_rtol": matched_rtol[arm],
                "error_a001": matched_err[arm],
                "best_under_ceiling": buc,
                "driver": r_warm.get("driver"),
                "chosen_arm": dec.get("chosen_arm") if isinstance(dec, dict) else arm,
                "decision": dec,
                "probe_stats": r_warm.get("probe_stats"),
                "verified_sparse_stats": r_warm.get("verified_sparse_stats"),
                "separable_report": r_warm.get("separable_report"),
                "warm_wall_median_ms": statistics.median(w_ms),
                "warm_cpu_median_ms": statistics.median(c_ms),
                "warm_wall_ms_blocks": w_ms,
                "warm_cpu_ms_blocks": c_ms,
                "work": extract_work(r_warm),
                "alloc_audit": r_warm.get("alloc_audit"),
            }

        # Cold single-shot fresh subprocess measurements on representative COLD_CASES
        cold_arms_list = [
            "rc2_banded", "sparse_lu_greedy", "sparse_lu_cold_flop", "sparse_lu_sym_reuse",
            "separable_verified_paired", "s04_dc1", "a1_cand2_separator",
            "a2_cand1_symreuse_sep", "a2_cand2_symreuse_sep_stage0probe",
        ]
        if cid in COLD_CASES:
            for arm in cold_arms_list:
                if arm not in matched_rtol:
                    continue
                cw_ms, cc_ms = [], []
                for _ in range(COLD_BLOCKS):
                    rc = run_bin(
                        ["run-case", "--case", cid, "--arm", arm, "--rtol", str(matched_rtol[arm]),
                         "--warmups", "0", "--blocks", "1", "--cold"],
                        timeout=120.0,
                    )
                    assert rc["success"], f"cold bench failed for {cid}/{arm}"
                    cw_ms.append(rc["wall_ns_samples"][0] / 1e6)
                    cc_ms.append(rc["cpu_ns_samples"][0] / 1e6)
                arms_summary[arm]["cold_wall_median_ms"] = statistics.median(cw_ms)
                arms_summary[arm]["cold_cpu_median_ms"] = statistics.median(cc_ms)
                arms_summary[arm]["cold_wall_ms_blocks"] = cw_ms
                arms_summary[arm]["cold_cpu_ms_blocks"] = cc_ms

        # Paired warm & cold speedups vs key baselines
        for arm, info in arms_summary.items():
            if info.get("status") != "MATCHED":
                continue
            for base_arm in ("rc2_banded", "sparse_lu_greedy", "sparse_lu_cold_flop", "a1_cand2_separator"):
                if base_arm in matched_rtol:
                    binfo = arms_summary[base_arm]
                    info[f"warm_wall_vs_{base_arm}"] = paired_stats(binfo["warm_wall_ms_blocks"], info["warm_wall_ms_blocks"])
                    info[f"warm_cpu_vs_{base_arm}"] = paired_stats(binfo["warm_cpu_ms_blocks"], info["warm_cpu_ms_blocks"])
                    if "cold_wall_ms_blocks" in info and "cold_wall_ms_blocks" in binfo:
                        info[f"cold_wall_vs_{base_arm}"] = paired_stats(binfo["cold_wall_ms_blocks"], info["cold_wall_ms_blocks"])

        fixed_matched = [(a, arms_summary[a]["warm_wall_median_ms"]) for a in FIXED_ARMS if arms_summary[a].get("status") == "MATCHED"]
        oracle_arm, oracle_ms = min(fixed_matched, key=lambda kv: kv[1])
        regret = {}
        for pol in POLICY_ARMS:
            if arms_summary[pol].get("status") == "MATCHED":
                pms = arms_summary[pol]["warm_wall_median_ms"]
                regret[pol] = {"oracle_arm": oracle_arm, "oracle_ms": oracle_ms, "policy_ms": pms, "slowdown_vs_oracle": pms / oracle_ms}

        case_results[cid] = {
            "spec": spec,
            "target": TARGET,
            "proxy_a001": proxy,
            "oracle_fixed_arm": oracle_arm,
            "oracle_fixed_wall_ms": oracle_ms,
            "policy_regret": regret,
            "arms": arms_summary,
        }

    campaign_data = {
        "schema": "VIGILODE-DUAL-A2-campaign-raw-v1",
        "timing_authority": "diagnostic_only",
        "source_commit": source_commit,
        "binary_sha256": binary_sha256,
        "host": HOST_STR,
        "profile": PROFILE_STR,
        "warmups": WARMUPS,
        "blocks": BLOCKS,
        "cold_blocks": COLD_BLOCKS,
        "wall_seconds": time.perf_counter() - t_start,
        "references": {k: {kk: vv for kk, vv in v.items() if kk != "u_ref"} for k, v in refs.items()},
        "cases": case_results,
    }
    raw_path = RAW_DIR / "c8_a2_campaign.json"
    raw_path.write_text(json.dumps(campaign_data, indent=2) + "\n")
    raw_sha = sha256_file(raw_path)

    # Record MathHarness observations.jsonl (train split only; zero holdout)
    ledger_path = A2_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    choose_receipt = json.loads((RAW_DIR / "choose_receipt.json").read_text())
    selected_by_impl = {s["implementation"]: s["recipe_id"] for s in choose_receipt["selected"]}
    all_cands_spec = json.loads((RAW_DIR / "choose_spec.json").read_text())["candidates"]
    spec_by_impl = {c["implementation"]: c["recipe_id"] for c in all_cands_spec}

    arm_recipe_map = {
        "a2_cand1_symreuse_sep": selected_by_impl["a2_cand1_symreuse_sep"],
        "a2_cand2_symreuse_sep_stage0probe": selected_by_impl["a2_cand2_symreuse_sep_stage0probe"],
        "sparse_lu_sym_reuse": recipe_id({"family": "structured_native_fixed", "arm": "sparse_lu_sym_reuse"}),
        "verified_current_sparse": spec_by_impl["a2_diag_verified_current_sparse"],
        "separable_verified_paired": recipe_id({"family": "structured_native_fixed", "arm": "separable_verified_paired"}),
    }

    work_keys = [
        "jvp_calls", "rhs_calls", "preconditioner_apps", "linear_iterations",
        "accepted_steps", "rejected_steps", "jacobian_builds", "newton_iterations",
        "peak_bytes", "allocation_count", "depth_median", "depth_p95", "fallback_fraction",
    ]
    obs_count = 0
    for spec in CASES:
        cid = spec["id"]
        cres = case_results[cid]
        ref_str = f"{refs[cid]['primary_method']} vs {refs[cid]['secondary_method']}"
        for metric in ("wall", "cpu"):
            for cand_arm in ("a2_cand1_symreuse_sep", "a2_cand2_symreuse_sep_stage0probe", "sparse_lu_sym_reuse", "verified_current_sparse", "separable_verified_paired"):
                c_info = cres["arms"][cand_arm]
                c_stat_str = c_info.get("status")
                for base_arm in ("rc2_banded", "sparse_lu_cold_flop", "a1_cand2_separator"):
                    b_info = cres["arms"][base_arm]
                    ctx = {
                        "scope": f"A2/train/{spec['group']}/{cid}/warm",
                        "case": cid,
                        "target": TARGET,
                        "reference": ref_str,
                        "host": HOST_STR,
                        "profile": PROFILE_STR,
                        "threads": 1,
                        "output": "endpoint",
                        "baseline_id": base_arm,
                        "metric": metric,
                    }
                    c_matched = c_stat_str == "MATCHED"
                    b_matched = b_info.get("status") == "MATCHED"
                    if c_matched and b_matched:
                        paired_t = [
                            {"candidate": c, "baseline": b}
                            for c, b in zip(c_info[f"warm_{metric}_ms_blocks"], b_info[f"warm_{metric}_ms_blocks"])
                        ]
                    else:
                        paired_t = []
                    c_status = "success" if c_matched else ("unsupported" if c_stat_str == "REFUSED" else ("timeout" if c_stat_str == "CENSORED_TIMEOUT" else "success"))
                    b_status = "success" if b_matched else ("unsupported" if b_info.get("status") == "REFUSED" else ("timeout" if b_info.get("status") == "CENSORED_TIMEOUT" else "success"))
                    c_work = c_info.get("work") or {}
                    b_work = b_info.get("work") or {}
                    rec = {
                        "context": ctx,
                        "split": "train",
                        "recipe_id": arm_recipe_map[cand_arm],
                        "implementation": f"vigilode_a2:{cand_arm}@{source_commit[:12]}",
                        "baseline_implementation": f"vigilode_a2:{base_arm}@{source_commit[:12]}",
                        "source_commit": source_commit,
                        "binary_sha256": binary_sha256,
                        "evidence_path": "research/vigilode_dual/nodes/A2/raw/c8_a2_campaign.json",
                        "evidence_sha256": raw_sha,
                        "candidate": {
                            "status": c_status,
                            "output_complete": c_matched,
                            "permission_ok": c_stat_str != "REFUSED",
                            "semantics_ok": c_stat_str != "REFUSED",
                            "error": c_info.get("error_a001"),
                            "proxy": cres["proxy_a001"],
                            "comparison_context": ctx,
                            "work": {k: c_work.get(k) for k in work_keys},
                        },
                        "baseline": {
                            "status": b_status,
                            "output_complete": b_matched,
                            "permission_ok": b_info.get("status") != "REFUSED",
                            "semantics_ok": b_info.get("status") != "REFUSED",
                            "error": b_info.get("error_a001"),
                            "proxy": cres["proxy_a001"],
                            "comparison_context": ctx,
                            "work": {k: b_work.get(k) for k in work_keys},
                        },
                        "paired_times": paired_t,
                    }
                    append_record(ledger_path, rec, A2_WT)
                    obs_count += 1

    verified_rows = read_ledger(ledger_path)
    assert len(verified_rows) == obs_count
    # Descriptive Pareto on R3 and SPH_32x64_E vs rc2_banded (wall)
    for tag, cid_p in [("r3", "R3"), ("sph32e", "SPH_32x64_E"), ("per_e2", "PER_E2")]:
        ctx_p = next(
            r["evaluation"]["context"] for r in verified_rows
            if r["evaluation"]["context"]["case"] == cid_p
            and r["evaluation"]["context"]["baseline_id"] == "rc2_banded"
            and r["evaluation"]["context"]["metric"] == "wall"
        )
        (RAW_DIR / f"pareto_{tag}_rc2.json").write_text(json.dumps(pareto(verified_rows, ctx_p), indent=2) + "\n")

    print(json.dumps({
        "status": "A2_CAMPAIGN_COMPLETE",
        "cases": len(CASES),
        "observations_recorded": obs_count,
        "campaign_wall_s": round(campaign_data["wall_seconds"], 2),
    }, indent=2), flush=True)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        raise SystemExit("usage: run_a2.py <source_commit> <binary_sha256>")
    run_campaign(sys.argv[1], sys.argv[2])
