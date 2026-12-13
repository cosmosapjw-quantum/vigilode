#!/usr/bin/env python3
"""Balanced Latin-square C8 cost, allocation, and peak-RSS benchmark runner.

Runs 12 balanced blocks (3 full 4x4 Latin-square rotations) x 4 arms
(unchanged_control, guard, candidate_a, candidate_b) x 3 dimensions (64, 65, 180)
under --profile measurement, 1 thread, optional CPU pinning (taskset -c 0),
recording /proc/loadavg before/after each block and writing raw/cost-measurement.jsonl.gz
and COST_SUMMARY.json.
"""
import gzip
import json
import os
import shutil
import statistics
import subprocess
import sys
from pathlib import Path

ARMS = ["unchanged_control", "guard", "candidate_a", "candidate_b"]
DIMS = [64, 65, 180]
BLOCKS = 12


def loadavg():
    try:
        return Path("/proc/loadavg").read_text().strip()
    except OSError:
        return "unavailable"


def iqr(vals):
    if len(vals) < 4:
        return 0.0
    qs = statistics.quantiles(vals, n=4)
    return qs[2] - qs[0]


def main():
    guard_bin = sys.argv[1]
    cand_bin = sys.argv[2]
    out_gz = Path(sys.argv[3])
    out_summary = Path(sys.argv[4])
    out_gz.parent.mkdir(parents=True, exist_ok=True)

    taskset = shutil.which("taskset")
    use_taskset = False
    if taskset:
        probe = subprocess.run([taskset, "-c", "0", "true"], capture_output=True)
        use_taskset = probe.returncode == 0

    env = os.environ.copy()
    for k in (
        "RUST_TEST_THREADS",
        "RAYON_NUM_THREADS",
        "OPENBLAS_NUM_THREADS",
        "MKL_NUM_THREADS",
        "OMP_NUM_THREADS",
    ):
        env[k] = "1"

    rows = []
    block_loadavgs = []
    for block in range(BLOCKS):
        rot = block % 4
        order = ARMS[rot:] + ARMS[:rot]
        la_before = loadavg()
        for n in DIMS:
            for arm in order:
                exe = guard_bin if arm in ("unchanged_control", "guard") else cand_bin
                cmd = ([taskset, "-c", "0"] if use_taskset else []) + [exe, arm, str(n), str(block)]
                proc = subprocess.run(cmd, capture_output=True, text=True, check=True, env=env, timeout=150)
                rec = json.loads(proc.stdout.strip())
                rec["order_in_block"] = order
                rec["pinned_cpu0"] = use_taskset
                rows.append(rec)
        la_after = loadavg()
        block_loadavgs.append({"block": block, "order": order, "before": la_before, "after": la_after})

    raw_bytes = ("\n".join(json.dumps(r, sort_keys=True) for r in rows) + "\n").encode()
    out_gz.write_bytes(gzip.compress(raw_bytes, mtime=0))

    # Summarize per (n, arm) and paired block ratios vs guard
    summary = {
        "schema": "vigilode.rc.safe_mass.cost_summary.v1",
        "blocks": BLOCKS,
        "dims": DIMS,
        "arms": ARMS,
        "pinned_cpu0": use_taskset,
        "band_scratch_excluded": True,
        "loadavg_blocks": block_loadavgs,
        "per_dim": {},
        "statistical_limits": (
            "12 balanced Latin-square blocks under single-thread measurement profile; "
            "median and IQR reported alongside paired within-block ratios against unmodified "
            "928f9952a guard to control host drift. Shared workstation background loadavg is "
            "logged per block; microsecond differences below IQR are not claimed as strict speedups."
        ),
    }

    by_key = {}
    for r in rows:
        by_key.setdefault((r["n"], r["arm"]), []).append(r)

    for n in DIMS:
        dim_entry = {}
        guard_rows = {r["block"]: r for r in by_key[(n, "guard")]}
        for arm in ARMS:
            ar = by_key[(n, arm)]
            fac = [r["factor_ns_per_call"] for r in ar]
            sol = [r["solve_ns_per_8stages"] for r in ar]
            tot = [r["total_solve_ns"] for r in ar]
            rss = [r["peak_rss_kb"] for r in ar]
            paired_tot_ratio = [
                r["total_solve_ns"] / guard_rows[r["block"]]["total_solve_ns"]
                for r in ar
            ]
            paired_fac_ratio = [
                r["factor_ns_per_call"] / guard_rows[r["block"]]["factor_ns_per_call"]
                for r in ar
            ]
            paired_sol_ratio = [
                r["solve_ns_per_8stages"] / guard_rows[r["block"]]["solve_ns_per_8stages"]
                for r in ar
            ]
            ws_vals = [r["ws_cached_solve_ns"] for r in ar if r.get("ws_cached_solve_ns") is not None]
            entry = {
                "factor_ns_median": statistics.median(fac),
                "factor_ns_iqr": iqr(fac),
                "solve_8stages_ns_median": statistics.median(sol),
                "solve_8stages_ns_iqr": iqr(sol),
                "total_solve_ns_median": statistics.median(tot),
                "total_solve_ns_iqr": iqr(tot),
                "paired_factor_ratio_vs_guard_median": statistics.median(paired_fac_ratio),
                "paired_solve_ratio_vs_guard_median": statistics.median(paired_sol_ratio),
                "paired_total_ratio_vs_guard_median": statistics.median(paired_tot_ratio),
                "paired_total_ratio_vs_guard_iqr": iqr(paired_tot_ratio),
                "direct_alloc_requests_max": max(r["direct_alloc_requests"] for r in ar),
                "direct_alloc_bytes_max": max(r["direct_alloc_bytes"] for r in ar),
                "steady_alloc_requests_max": max(r["steady_max_alloc_requests"] for r in ar),
                "steady_alloc_bytes_max": max(r["steady_max_alloc_bytes"] for r in ar),
                "full_alloc_requests_median": statistics.median(r["full_alloc_requests"] for r in ar),
                "full_alloc_bytes_median": statistics.median(r["full_alloc_bytes"] for r in ar),
                "additional_scans_per_step": ar[0]["additional_scans_per_step"],
                "accepted_steps": ar[0]["accepted_steps"],
                "rejected_steps": ar[0]["rejected_steps"],
                "rhs_calls": ar[0]["counters"]["rhs_calls"],
                "jacobian_builds": ar[0]["counters"]["jacobian_builds"],
                "peak_rss_kb_median": statistics.median(rss),
                "final_bits_head": ar[0]["final_bits_head"],
                "final_bits_identical_to_guard": ar[0]["final_bits_head"] == guard_rows[0]["final_bits_head"],
            }
            if ws_vals:
                entry["ws_cached_solve_ns_median"] = statistics.median(ws_vals)
                entry["ws_cached_ratio_vs_guard_median"] = statistics.median(
                    r["ws_cached_solve_ns"] / guard_rows[r["block"]]["total_solve_ns"] for r in ar
                )
            dim_entry[arm] = entry
        summary["per_dim"][str(n)] = dim_entry

    out_summary.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(f"C8_LATIN_COMPLETE rows={len(rows)} pinned_cpu0={use_taskset}")


if __name__ == "__main__":
    main()
