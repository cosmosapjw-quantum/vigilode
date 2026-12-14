"""Un-instrumented Williams 12-block paired benchmark runner, statistical aggregator
(median of block ratios, IQR, deterministic bootstrap 95% CI, worst-block ratio),
second-CPU replication, and AS40 independent clean-rebuild verifier (`§12`/`§14`)."""

from __future__ import annotations

import hashlib
import json
import math
import os
from pathlib import Path
import random
import shutil
import statistics
import subprocess
from typing import Any


def file_sha256(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def _bootstrap_median_ci(vals: list[float], n_boot: int = 2000, seed: int = 20261214) -> tuple[float, float]:
    if not vals:
        return (math.nan, math.nan)
    rng = random.Random(seed)
    k = len(vals)
    meds = sorted(statistics.median(rng.choices(vals, k=k)) for _ in range(n_boot))
    lo = meds[int(0.025 * n_boot)]
    hi = meds[min(n_boot - 1, int(0.975 * n_boot))]
    return (lo, hi)


def _summarize_ratios(block_ratios: list[float], seed: int = 20261214) -> dict[str, Any]:
    s = sorted(block_ratios)
    med = statistics.median(s)
    q1 = statistics.quantiles(s, n=4)[0] if len(s) >= 4 else s[0]
    q3 = statistics.quantiles(s, n=4)[2] if len(s) >= 4 else s[-1]
    ci_lo, ci_hi = _bootstrap_median_ci(s, seed=seed)
    return {
        "n_blocks": len(s),
        "median_ratio": med,
        "speedup_vs_baseline": (1.0 / med) if med > 0.0 else math.nan,
        "iqr": q3 - q1,
        "q1": q1,
        "q3": q3,
        "bootstrap95_ci": [ci_lo, ci_hi],
        "best_block_ratio": s[0],
        "worst_block_ratio": s[-1],
        "block_ratios": block_ratios,
    }


def run_williams_on_cpu(
    bench_bin: Path,
    cpu: int,
    blocks: int = 12,
    timeout_s: int = 300,
) -> dict[str, Any]:
    """Execute un-instrumented Williams balanced paired timing pinned to a single CPU core."""
    env = os.environ.copy()
    env["RAYON_NUM_THREADS"] = "1"
    env["OPENBLAS_NUM_THREADS"] = "1"
    env["OMP_NUM_THREADS"] = "1"
    cmd = ["taskset", "-c", str(cpu), str(bench_bin), "--williams-bench", "--blocks", str(blocks)]
    proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout_s, env=env, check=True)
    payload = json.loads(proc.stdout)
    payload["cpu"] = int(cpu)
    payload["binary_path"] = str(bench_bin)
    payload["binary_sha256"] = file_sha256(bench_bin)
    payload["loadavg_after"] = list(os.getloadavg())
    return payload


def summarize_williams_payload(payload: dict[str, Any]) -> dict[str, Any]:
    """Compute exact per-problem, per-arm block-paired ratios against each problem's
    designated baseline (`protected_jf_rodas5p` for MF/F07, `ref_alloc_band_as_dense` for F06)."""
    blocks = int(payload["blocks"])

    # 1. Matrix-free problems vs protected_jf_rodas5p
    mf_by_prob: dict[str, dict[tuple[int, str], dict[str, Any]]] = {}
    for row in payload.get("mf_rows", []):
        mf_by_prob.setdefault(row["problem_id"], {})[(int(row["block"]), row["arm"])] = row

    mf_summary: dict[str, Any] = {}
    for pid, grid in sorted(mf_by_prob.items()):
        arms = sorted({arm for (_, arm) in grid})
        prob_res: dict[str, Any] = {}
        for arm in arms:
            ratios = []
            errors = []
            jvps = []
            pcs = []
            walls = []
            all_ok = True
            for blk in range(blocks):
                r_arm = grid[(blk, arm)]
                r_base = grid[(blk, "protected_jf_rodas5p")]
                all_ok = all_ok and bool(r_arm["success"])
                ratios.append(float(r_arm["wall_seconds"]) / max(float(r_base["wall_seconds"]), 1e-12))
                errors.append(float(r_arm["rel_error"]))
                jvps.append(int(r_arm["jvp_calls"]))
                pcs.append(int(r_arm["pc_apps"]))
                walls.append(float(r_arm["wall_seconds"]))
            st = _summarize_ratios(ratios)
            st["all_blocks_success"] = all_ok
            st["median_wall_seconds"] = statistics.median(walls)
            st["max_rel_error"] = max(errors)
            st["jvp_calls"] = jvps[0]
            st["pc_apps"] = pcs[0]
            prob_res[arm] = st
        mf_summary[pid] = prob_res

    # 2. F06 zero-alloc band-to-dense vs ref_alloc_band_as_dense
    f06_by_prob: dict[str, dict[tuple[int, str], dict[str, Any]]] = {}
    for row in payload.get("f06_rows", []):
        f06_by_prob.setdefault(row["problem_id"], {})[(int(row["block"]), row["arm"])] = row

    f06_summary: dict[str, Any] = {}
    for pid, grid in sorted(f06_by_prob.items()):
        ratios = []
        checksum_match = True
        for blk in range(blocks):
            r_fast = grid[(blk, "f06_zero_alloc_band_dense")]
            r_ref = grid[(blk, "ref_alloc_band_as_dense")]
            ratios.append(float(r_fast["wall_seconds"]) / max(float(r_ref["wall_seconds"]), 1e-12))
            if abs(float(r_fast["checksum"]) - float(r_ref["checksum"])) != 0.0:
                checksum_match = False
        st = _summarize_ratios(ratios)
        st["exact_checksum_match_all_blocks"] = checksum_match
        f06_summary[pid] = st

    # 3. F07 r=2 spatial-temporal vs protected_jf_rodas5p
    f07_grid = {(int(r["block"]), r["arm"]): r for r in payload.get("f07_rows", [])}
    f07_arms = sorted({arm for (_, arm) in f07_grid})
    f07_summary: dict[str, Any] = {}
    for arm in f07_arms:
        ratios = []
        errs = []
        drifts = []
        nsd_all = True
        for blk in range(blocks):
            r_arm = f07_grid[(blk, arm)]
            r_base = f07_grid[(blk, "protected_jf_rodas5p")]
            ratios.append(float(r_arm["wall_seconds"]) / max(float(r_base["wall_seconds"]), 1e-12))
            errs.append(float(r_arm["weighted_l2_error"]))
            drifts.append(float(r_arm["mass_conservation_drift"]))
            nsd_all = nsd_all and bool(r_arm["nsd_certified"])
        st = _summarize_ratios(ratios)
        st["nsd_certified_all_blocks"] = nsd_all
        st["max_weighted_l2_error"] = max(errs)
        st["max_mass_conservation_drift"] = max(drifts)
        f07_summary[arm] = st

    return {
        "cpu": payload.get("cpu"),
        "blocks": blocks,
        "binary_sha256": payload.get("binary_sha256"),
        "timing_authority": "diagnostic_only",
        "mf_summary": mf_summary,
        "f06_summary": f06_summary,
        "f07_summary": f07_summary,
    }


def run_independent_clean_rebuild_check(
    worktree: Path,
    temp_target_dir: Path,
    primary_bench_bin: Path,
    cpu: int = 8,
) -> dict[str, Any]:
    """AS40 independent clean rebuild verification: compile `autosim_evolution_bench` into a
    fresh isolated target directory, compare outputs/determinism against the primary binary,
    and remove the temporary target directory afterward to preserve NVMe budget."""
    temp_target = Path(temp_target_dir)
    if temp_target.exists():
        shutil.rmtree(temp_target)
    temp_target.mkdir(parents=True)
    env = os.environ.copy()
    env["CARGO_TARGET_DIR"] = str(temp_target)
    env["CARGO_BUILD_JOBS"] = "4"
    env["RUSTFLAGS"] = "-C target-cpu=native"
    env["RAYON_NUM_THREADS"] = "1"
    env["OPENBLAS_NUM_THREADS"] = "1"
    env["OMP_NUM_THREADS"] = "1"

    try:
        subprocess.run(
            [
                "cargo",
                "build",
                "-p",
                "vigilode",
                "--example",
                "autosim_evolution_bench",
                "--profile",
                "measurement",
                "--locked",
                "--offline",
            ],
            cwd=str(worktree),
            env=env,
            capture_output=True,
            text=True,
            timeout=300,
            check=True,
        )
        rebuilt_bin = temp_target / "measurement/examples/autosim_evolution_bench"
        rebuilt_sha = file_sha256(rebuilt_bin)
        primary_sha = file_sha256(primary_bench_bin)

        # Verify bitwise identical outputs on all 3 rollout modes & 3-block Williams smoke
        rollout_match = True
        for mode in ("Numerical", "Closure", "Discovery"):
            req = json.dumps({"mode": mode, "y0": [1.2, -0.5], "coupling": 0.5, "dt": 0.05, "n_steps": 4})
            p1 = json.loads(subprocess.run([str(primary_bench_bin), "--autosim-rollout", req], capture_output=True, text=True, check=True).stdout)
            p2 = json.loads(subprocess.run([str(rebuilt_bin), "--autosim-rollout", req], capture_output=True, text=True, check=True).stdout)
            if p1["trajectory"] != p2["trajectory"]:
                rollout_match = False

        w_rep = summarize_williams_payload(run_williams_on_cpu(rebuilt_bin, cpu=cpu, blocks=4))
        return {
            "schema": "vigilode.autosim.as40_clean_rebuild.v1",
            "primary_binary_sha256": primary_sha,
            "rebuilt_binary_sha256": rebuilt_sha,
            "binary_hash_identical": primary_sha == rebuilt_sha,
            "rollout_trajectories_bitwise_identical": rollout_match,
            "rebuilt_williams_4block_summary": w_rep,
            "temp_target_cleaned": True,
        }
    finally:
        if temp_target.exists():
            shutil.rmtree(temp_target, ignore_errors=True)
