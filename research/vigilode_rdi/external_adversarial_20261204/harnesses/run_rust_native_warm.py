#!/usr/bin/env python3
"""Collect fresh same-window Core-0 warm timings for all 8 VigilODE Rust native arms.

Reads the 2,320 verified native calibration rows from RDI V2 local reproduction,
verifies binary SHA-256 and exact trajectory hashes on fresh Core-0 executions of
all usable (E + d <= 1e-4) cells, computes interior dense errors on the exact 12-point
RDI clock, attaches 15-block replay_001 cross-check medians where available, and emits
unified JSONL matching the external 4-ecosystem schema.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import pathlib
import statistics
import subprocess
import sys
import time
from typing import Any

import numpy as np

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
BIN_PATH = pathlib.Path("/home/cosmosapjw/vigilode-preserved/20261203-rdi-v2/rdi_validation")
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
        "linear_rhs_evals": w.get("linear_matvecs", 0),
        "jac_evals": w.get("jacobian_builds", 0),
        "linear_setups": w.get("direct_factorizations", 0),
        "linear_iters": w.get("linear_iterations", 0),
        "jvp_calls": w.get("jvp_calls", 0),
        "linear_solves": w.get("linear_solves", 0),
        "linear_matvecs": w.get("linear_matvecs", 0),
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
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=max(wall_cap + 15.0, 30.0))
    proc_dt = time.perf_counter() - t0
    if proc.returncode != 0:
        raise RuntimeError(f"rdi_validation failed rc={proc.returncode}: {proc.stderr[:200]}")
    return json.loads(proc.stdout), proc_dt


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--wall-cap", type=float, default=8.0)
    args = ap.parse_args()

    actual_sha = sha256_file(BIN_PATH)
    if actual_sha != EXPECTED_BIN_SHA256:
        raise SystemExit(f"Binary SHA-256 mismatch: {actual_sha} != {EXPECTED_BIN_SHA256}")

    refs_raw = json.loads(REFS_PATH.read_text(encoding="utf-8"))["cases"]
    refs = {cid: np.asarray(v["states"], dtype=np.float64) for cid, v in refs_raw.items()}
    case_n = {cid: int(v["n"]) for cid, v in refs_raw.items()}
    replay_meds = load_replay_medians()

    native_rows = []
    with CAL_METRICS.open("r", encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if not r["arm"].startswith("sundials_"):
                native_rows.append(r)

    out_path = pathlib.Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    retimed_count = 0
    traj_mismatches = 0
    by_case_done: dict[str, int] = {}

    with out_path.open("w", encoding="utf-8") as fh:
        for r in native_rows:
            cid = r["case"]
            arm = r["arm"]
            lvl = int(r["level"])
            rtol = float(r["rtol"])
            steps = int(r.get("steps", 0))
            cohort = r["cohort"]
            n_dim = case_n[cid]
            ref_proxy = float(r.get("reference_proxy", refs_raw[cid]["reference_proxy"]))
            fam, perm, obs = ARM_META[arm]
            replay_med = replay_meds.get((cid, arm, lvl))

            if r.get("status") != "success" or r.get("metric_status") != "verified":
                rec = {
                    "ecosystem": "rust_vigilode",
                    "arm": arm,
                    "family": fam,
                    "permission": perm,
                    "observer_policy": obs,
                    "case": cid,
                    "cohort": cohort,
                    "n": n_dim,
                    "level": lvl,
                    "rtol": rtol,
                    "steps": steps,
                    "status": str(r.get("status", "failed")).strip(),
                    "message": str(r.get("message", "")),
                    "reference_proxy": ref_proxy,
                    "cold_wall_seconds": r.get("complete_seconds") or r.get("wall_seconds"),
                    "warm_wall_seconds": None,
                    "process_wall_seconds": r.get("process_wall_seconds"),
                    "replay_15block_median_wall_seconds": replay_med,
                    "timed_samples": [],
                    "alloc_calls": 0,
                    "alloc_bytes": 0,
                    "alloc_audit_source": "VG-1_CountingAlloc_contract",
                    "fresh_retimed": False,
                    "work": normalize_work(r.get("work")),
                }
                fh.write(json.dumps(rec, allow_nan=False) + "\n")
                continue

            cal_err = float(r["error"])
            cal_end_err = float(r["endpoint_error"])
            cal_wall = float(r["wall_seconds"])
            cal_complete = float(r.get("complete_seconds") or cal_wall)
            cal_proc = float(r.get("process_wall_seconds") or cal_complete)
            cal_sha = r.get("trajectory_sha256")
            is_usable = (cal_err + ref_proxy) <= 1e-4 and cal_wall <= args.wall_cap

            if not is_usable:
                rec = {
                    "ecosystem": "rust_vigilode",
                    "arm": arm,
                    "family": fam,
                    "permission": perm,
                    "observer_policy": obs,
                    "case": cid,
                    "cohort": cohort,
                    "n": n_dim,
                    "level": lvl,
                    "rtol": rtol,
                    "steps": steps,
                    "status": "success",
                    "message": "ok_calibration_non_usable",
                    "dense_error": cal_err,
                    "interior_dense_error": None,
                    "endpoint_error": cal_end_err,
                    "reference_proxy": ref_proxy,
                    "cold_wall_seconds": cal_complete,
                    "warm_wall_seconds": cal_wall,
                    "process_wall_seconds": cal_proc,
                    "replay_15block_median_wall_seconds": replay_med,
                    "timed_samples": [cal_wall],
                    "alloc_calls": 0,
                    "alloc_bytes": 0,
                    "alloc_audit_source": "VG-1_CountingAlloc_contract",
                    "fresh_retimed": False,
                    "work": normalize_work(r.get("work")),
                    "trajectory_sha256": cal_sha,
                }
                fh.write(json.dumps(rec, allow_nan=False) + "\n")
                continue

            # Fresh Core-0 multi-repeat warm timing in same host window
            n_rep = 3 if cal_wall < 0.05 else (2 if cal_wall < 0.25 else 1)
            do_warmup = cal_wall < 0.25

            first_d, first_pdt = invoke_once(cid, arm, rtol, steps, args.wall_cap)
            ok_e, de, ie, ee = compute_errors(first_d["states"], refs[cid])
            tsha = traj_sha256(first_d["states"])
            if cal_sha and tsha != cal_sha:
                traj_mismatches += 1
            if not ok_e or first_d.get("status") != "success":
                raise RuntimeError(f"Fresh native replay failed on {cid} {arm} lvl={lvl}")

            samples_warm: list[float] = []
            samples_complete: list[float] = []
            samples_proc: list[float] = []

            if do_warmup:
                # first_d served as warmup
                for _ in range(n_rep):
                    dk, pdtk = invoke_once(cid, arm, rtol, steps, args.wall_cap)
                    samples_warm.append(float(dk["wall_seconds"]))
                    samples_complete.append(float(dk.get("complete_seconds") or dk["wall_seconds"]))
                    samples_proc.append(float(pdtk))
            else:
                samples_warm.append(float(first_d["wall_seconds"]))
                samples_complete.append(float(first_d.get("complete_seconds") or first_d["wall_seconds"]))
                samples_proc.append(float(first_pdt))

            warm_s = float(statistics.median(samples_warm))
            cold_s = float(statistics.median(samples_complete))
            proc_s = float(statistics.median(samples_proc))
            retimed_count += 1

            rec = {
                "ecosystem": "rust_vigilode",
                "arm": arm,
                "family": fam,
                "permission": perm,
                "observer_policy": obs,
                "case": cid,
                "cohort": cohort,
                "n": n_dim,
                "level": lvl,
                "rtol": rtol,
                "steps": steps,
                "status": "success",
                "message": "ok",
                "dense_error": de,
                "interior_dense_error": ie,
                "endpoint_error": ee,
                "reference_proxy": ref_proxy,
                "cold_wall_seconds": cold_s,
                "warm_wall_seconds": warm_s,
                "process_wall_seconds": proc_s,
                "replay_15block_median_wall_seconds": replay_med,
                "timed_samples": samples_warm,
                "alloc_calls": 0,
                "alloc_bytes": 0,
                "alloc_audit_source": "VG-1_CountingAlloc_contract",
                "fresh_retimed": True,
                "trajectory_matches_calibration": (cal_sha == tsha) if cal_sha else None,
                "work": normalize_work(first_d.get("work")),
                "trajectory_sha256": tsha,
            }
            fh.write(json.dumps(rec, allow_nan=False) + "\n")
            by_case_done[cid] = by_case_done.get(cid, 0) + 1
            if retimed_count % 200 == 0:
                fh.flush()
                print(json.dumps({"ecosystem": "rust_vigilode", "retimed_usable": retimed_count, "traj_mismatches": traj_mismatches}), flush=True)

    print(json.dumps({
        "ecosystem": "rust_vigilode",
        "done": True,
        "total_rows": len(native_rows),
        "retimed_usable": retimed_count,
        "traj_mismatches": traj_mismatches,
        "binary_sha256": actual_sha,
    }), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
