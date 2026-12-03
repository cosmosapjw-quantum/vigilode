#!/usr/bin/env python3
"""Collect validated timings and physical trajectories from the preserved Rust binary.

Uses the 2,320 native calibration rows only to select case/arm/settings. Every
selected row is executed again, including historical failures. Binary identity,
completion, the requested clock and every timed trajectory are checked. Distinct
finite trajectories are retained and their maximum error is reported. Historical
15-block replay medians remain separately labelled diagnostics. Unknown allocations
remain null. Cold process latency is unmeasured.
The internal timer includes backend/workspace setup and physical requested output.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import pathlib
import statistics
import subprocess
import sys
import time
from typing import Any

import numpy as np

WT = pathlib.Path(__file__).resolve().parents[4]
BIN_PATH: pathlib.Path | None = None
MEASUREMENT_SCHEMA = "RDI-external-measurement-v2"
EXPECTED_BIN_SHA256 = "deedef50a7f7f74d275e126cfc43646185a4ccd03f4395d2c8e7ecee5853139a"
CAL_METRICS = WT / "research/vigilode_rdi/local_benchmark/runtime/results/calibration_001/METRICS.jsonl"
REPLAY_TIMING = WT / "research/vigilode_rdi/local_benchmark/runtime/results/replay_001/TIMING.jsonl"
REFS_PATH = WT / "research/vigilode_rdi/V2/REFERENCES.json"

ARM_META = {
    "k1": ("imex_ark43_transport_fixed_l", "fixed_L_matrix_free", "frozen_h2_cubic_dense_no_step_clip"),
    "reset": ("imex_ark43_reset_fixed_l", "fixed_L_matrix_free", "frozen_h2_cubic_dense_no_step_clip"),
    "ark43": ("imex_ark43_native_spectral_sparse", "fixed_L_direct_or_fft", "frozen_h2_cubic_dense_no_step_clip"),
    "ark548": ("imex_ark548_native_spectral_sparse", "fixed_L_direct_or_fft", "native_dense_interpolant"),
    "sbdf3": ("imex_sbdf3_fixed_step", "fixed_L_direct_or_fft", "fixed_step_endpoint_or_interpolant"),
    "rodas": ("rosenbrock_rodas5p_sparse_native", "full_rhs_sparse_jacobian", "native_dense_interpolant"),
    "composite": ("composite_polyalgorithm_native", "full_rhs_matrix_free_or_sparse", "composite_hybrid_output"),
    "dopri5": ("explicit_erk_dopri5_native", "full_rhs_explicit", "endpoint_clip_explicit"),
}


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def traj_sha256(states: list[list[float]]) -> str:
    payload = json.dumps(states, separators=(",", ":"), allow_nan=False).encode("utf-8")
    return hashlib.sha256(payload).hexdigest()


def compute_errors(states: list[list[float]], ref_states: np.ndarray) -> tuple[bool, float, float, float]:
    arr = np.asarray(states, dtype=np.float64)
    if arr.shape != ref_states.shape or not np.all(np.isfinite(arr)):
        return False, float("nan"), float("nan"), float("nan")
    errs = []
    for k in range(arr.shape[0]):
        num = float(np.linalg.norm(arr[k] - ref_states[k]))
        den = max(float(np.linalg.norm(ref_states[k])), 1e-30)
        errs.append(num / den)
    dense_err = max(errs)
    interior_err = max(errs[1:-1]) if len(errs) > 2 else dense_err
    endpoint_err = errs[-1]
    return True, dense_err, interior_err, endpoint_err


def normalize_work(w: dict[str, Any] | None) -> dict[str, Any]:
    w = w or {}
    return {
        "accepted_steps": w.get("accepted_steps"),
        "rejected_steps": w.get("rejected_steps"),
        "rhs_evals": w.get("rhs_evaluations", w.get("rhs_calls")),
        "linear_rhs_evals": w.get("linear_matvecs"),
        "jac_evals": w.get("jacobian_builds"),
        "linear_setups": w.get("direct_factorizations"),
        "linear_iters": w.get("linear_iterations"),
        "jvp_calls": w.get("jvp_calls"),
        "linear_solves": w.get("linear_solves"),
        "linear_matvecs": w.get("linear_matvecs"),
    }


def load_replay_medians() -> dict[tuple[str, str, int], float]:
    by_key: dict[tuple[str, str, int], list[float]] = {}
    if not REPLAY_TIMING.exists():
        return {}
    with REPLAY_TIMING.open("r", encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if r.get("phase") != "timed" or r.get("status") != "success":
                continue
            ws = r.get("wall_seconds")
            if isinstance(ws, (int, float)) and ws > 0:
                by_key.setdefault((r["case"], r["arm"], int(r["level"])), []).append(float(ws))
    return {k: float(statistics.median(v)) for k, v in by_key.items() if v}


def invoke_once(case: str, arm: str, rtol: float, steps: int, wall_cap: float) -> tuple[dict[str, Any], float]:
    cmd = [str(BIN_PATH), "solve", case, arm, f"{rtol:.17g}", str(int(steps))]
    t0 = time.perf_counter()
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=wall_cap + 5.0)
    proc_dt = time.perf_counter() - t0
    if proc.returncode != 0:
        raise RuntimeError(f"rdi_validation failed rc={proc.returncode}: {proc.stderr[:200]}")
    return json.loads(proc.stdout), proc_dt


def validate_sample(d: dict[str, Any], reference: dict[str, Any], cap: float,
                    expected_hash: str | None = None) -> dict[str, Any]:
    result = {"status": d.get("status", "missing_status"), "valid": False, "complete": False}
    if result["status"] != "success":
        return dict(result, reason="solver_not_successful")
    if d.get("times") != reference["times"] or d.get("final_t") != reference["times"][-1]:
        return dict(result, reason="clock_or_final_time_mismatch")
    result["complete"] = True
    try:
        ok, de, ie, ee = compute_errors(d.get("states", []), np.asarray(reference["states"]))
    except (TypeError, ValueError):
        return dict(result, reason="nonfinite_or_shape")
    if not ok or not all(math.isfinite(v) for v in (de, ie, ee)):
        return dict(result, reason="nonfinite_or_shape")
    if d["states"][0] != reference["states"][0]:
        return dict(result, reason="initial_state_mismatch")
    wall = d.get("wall_seconds")
    if not isinstance(wall, (int, float)) or not math.isfinite(wall) or wall <= 0:
        return dict(result, reason="invalid_timer")
    h = traj_sha256(d["states"])
    result.update(wall_seconds=wall, dense_error=de, interior_dense_error=ie,
                  endpoint_error=ee, trajectory_sha256=h, clock_valid=True)
    if wall > cap:
        return dict(result, status="timeout", reason="solve_wall_cap_exceeded")
    return dict(result, valid=True, reason="validated",
                trajectory_matches_primary=(h == expected_hash) if expected_hash is not None else True)


def safe_invoke(case: str, arm: str, rtol: float, steps: int, cap: float) -> tuple[dict[str, Any], float]:
    start = time.perf_counter()
    try:
        return invoke_once(case, arm, rtol, steps, cap)
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "message": "external_process_watchdog"}, time.perf_counter() - start
    except (RuntimeError, json.JSONDecodeError) as exc:
        return {"status": "failed", "message": str(exc)[:300]}, time.perf_counter() - start


def main() -> int:
    global WT, BIN_PATH, CAL_METRICS, REPLAY_TIMING, REFS_PATH
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", required=True, type=pathlib.Path)
    ap.add_argument("--repo-root", type=pathlib.Path, default=WT)
    ap.add_argument("--binary", type=pathlib.Path, default=os.environ.get("VIGILODE_RDI_BINARY"))
    ap.add_argument("--expected-binary-sha256", default=EXPECTED_BIN_SHA256)
    ap.add_argument("--reference-dir", type=pathlib.Path)
    ap.add_argument("--calibration", type=pathlib.Path)
    ap.add_argument("--case", action="append", dest="cases")
    ap.add_argument("--arm", action="append", choices=sorted(ARM_META), dest="arms")
    ap.add_argument("--rtol", action="append", type=float, dest="rtols")
    ap.add_argument("--steps", action="append", type=int)
    ap.add_argument("--repeats", type=int, default=3)
    ap.add_argument("--wall-cap", type=float, default=8.0)
    args = ap.parse_args()
    if args.binary is None:
        ap.error("--binary or VIGILODE_RDI_BINARY is required; no implicit host executable")
    if not (0 < args.wall_cap <= 8 and 1 <= args.repeats <= 15):
        ap.error("require 0 < wall-cap <= 8 and 1 <= repeats <= 15")
    if args.out.exists():
        ap.error("output exists; choose a fresh output to preserve evidence")
    WT = args.repo_root.resolve()
    BIN_PATH = pathlib.Path(args.binary).resolve()
    CAL_METRICS = args.calibration or WT / "research/vigilode_rdi/local_benchmark/runtime/results/calibration_001/METRICS.jsonl"
    REPLAY_TIMING = WT / "research/vigilode_rdi/local_benchmark/runtime/results/replay_001/TIMING.jsonl"
    REFS_PATH = (args.reference_dir or WT / "research/vigilode_rdi/V2") / "REFERENCES.json"
    actual_sha = sha256_file(BIN_PATH)
    if actual_sha != args.expected_binary_sha256:
        ap.error(f"binary SHA mismatch: {actual_sha}")
    refs = json.loads(REFS_PATH.read_text())["cases"]
    if args.cases and set(args.cases) - refs.keys():
        ap.error("unknown case selection")
    rows = [json.loads(line) for line in CAL_METRICS.read_text().splitlines() if line.strip()]
    selected = [r for r in rows if r["arm"] in ARM_META
                and (not args.cases or r["case"] in args.cases)
                and (not args.arms or r["arm"] in args.arms)
                and (not args.rtols or any(math.isclose(float(r["rtol"]), x, rel_tol=1e-12, abs_tol=0) for x in args.rtols))
                and (not args.steps or int(r.get("steps", 0)) in args.steps)]
    if not selected:
        ap.error("selection has no calibration rows")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    counts: dict[str, int] = {}
    ref_sha = sha256_file(REFS_PATH)
    replay_meds = load_replay_medians()
    with args.out.open("x", encoding="utf-8") as fh:
        for row in selected:
            cid, arm = row["case"], row["arm"]
            ref = refs[cid]
            fam, perm, obs = ARM_META[arm]
            rec: dict[str, Any] = {
                "measurement_schema": MEASUREMENT_SCHEMA, "ecosystem": "rust_vigilode",
                "case": cid, "arm": arm, "cohort": "new" if cid.startswith("H") else "historical",
                "n": ref["n"], "family": fam, "permission": perm, "observer_policy": obs,
                "rtol": float(row["rtol"]), "steps": int(row.get("steps", 0)), "level": int(row["level"]),
                "reference_proxy": ref["reference_proxy"], "reference_sha256": ref_sha,
                "binary_sha256": actual_sha, "timing_authority": "diagnostic_only",
                "timing_scope": "solver_setup_integration_requested_output",
                "timing_scope_detail": "includes fresh backend/workspace, integration, physical requested output; excludes process launch, model construction, JSON I/O",
                "cold_wall_seconds": None, "cold_measurement_status": "not_measured",
                "warm_wall_seconds": None, "first_solve_wall_seconds": None, "warmup_wall_seconds": None,
                "wall_cap_seconds": args.wall_cap, "process_watchdog_seconds": args.wall_cap + 5,
                "alloc_calls": None, "alloc_bytes": None, "peak_traced_bytes": None,
                "allocation_scope": "not_measured", "alloc_audit_source": "not_instrumented_in_this_campaign",
                "timed_samples": [], "repeat_validation": [], "timed_repeats_validated": False,
                "fresh_retimed": False, "status": "not_run", "work": normalize_work(None),
                "trajectory_variants": [], "error_aggregation": "max_over_primary_and_validated_timed_repeats",
                "replay_15block_median_wall_seconds": replay_meds.get((cid, arm, int(row["level"]))),
            }
            first, process_s = safe_invoke(cid, arm, rec["rtol"], rec["steps"], args.wall_cap)
            primary = validate_sample(first, ref, args.wall_cap)
            rec.update(status=first.get("status", "failed"), message=first.get("message", ""),
                       first_solve_wall_seconds=first.get("wall_seconds"), first_process_wall_seconds=process_s,
                       primary_validation=primary, work=normalize_work(first.get("work")))
            if primary["valid"]:
                rec.update(requested_times=first["times"], requested_states=first["states"],
                           trajectory_sha256=primary["trajectory_sha256"], dense_error=primary["dense_error"],
                           interior_dense_error=primary["interior_dense_error"], endpoint_error=primary["endpoint_error"],
                           warmup_wall_seconds=first["wall_seconds"],
                           primary_dense_error=primary["dense_error"], primary_interior_dense_error=primary["interior_dense_error"],
                           primary_endpoint_error=primary["endpoint_error"],
                           trajectory_matches_calibration=primary["trajectory_sha256"] == row.get("trajectory_sha256"))
                process_samples = []
                for sample_index in range(args.repeats):
                    d, pdt = safe_invoke(cid, arm, rec["rtol"], rec["steps"], args.wall_cap)
                    check = validate_sample(d, ref, args.wall_cap, primary["trajectory_sha256"])
                    check.update(sample_index=sample_index, process_wall_seconds=pdt)
                    rec["repeat_validation"].append(check)
                    if not check["valid"]:
                        rec.update(status="repeat_validation_failed", message=check["reason"])
                        rec["failed_repeat_output"] = d
                        break
                    for metric in ("dense_error", "interior_dense_error", "endpoint_error"):
                        rec[metric] = max(rec[metric], check[metric])
                    if not check["trajectory_matches_primary"] and not any(v["trajectory_sha256"] == check["trajectory_sha256"] for v in rec["trajectory_variants"]):
                        rec["trajectory_variants"].append({"trajectory_sha256": check["trajectory_sha256"],
                            "requested_times": d["times"], "requested_states": d["states"]})
                    rec["timed_samples"].append(check["wall_seconds"])
                    process_samples.append(pdt)
                if len(rec["timed_samples"]) == args.repeats:
                    rec.update(status="success", message="validated_all_timed_repeats", fresh_retimed=True,
                               timed_repeats_validated=True, warm_wall_seconds=statistics.median(rec["timed_samples"]),
                               process_wall_seconds=statistics.median(process_samples))
                else:
                    rec["rejected_timing_samples"] = rec["timed_samples"]
                    rec["timed_samples"] = []
            else:
                rec["status"] = primary["status"] if primary["status"] != "success" else "validation_failed"
                rec["message"] = primary["reason"]
                rec["unvalidated_driver_output"] = first
            counts[rec["status"]] = counts.get(rec["status"], 0) + 1
            fh.write(json.dumps(rec, allow_nan=False, separators=(",", ":")) + "\n")
            fh.flush()
    print(json.dumps({"schema": MEASUREMENT_SCHEMA, "rows": len(selected), "dispositions": counts,
                      "binary_sha256": actual_sha, "output": str(args.out)}))
    return 0 if not any(k in counts for k in ("failed", "validation_failed", "repeat_validation_failed")) else 1


if __name__ == "__main__":
    raise SystemExit(main())
