#!/usr/bin/env python3
"""AF-3 quiet-host block orchestrator for VIGILODE-REFEREE-EXEC-FIX-20261208.

Enforces the strict Revision-1 quiet precondition (research/referee_exec_20261207/RL-N1/PREREGISTRATION.md §3
and OWNER_QUESTIONS.md OQ-5 default):
  - 1-minute load < 0.5 at block start AND block end (from /proc/loadavg);
  - SMT siblings of pinned CPUs idle (< 5.0% busy over a 1.0 s /proc/stat sample)
    at block start AND block end:
      * 1T pinned to CPU 2 (`taskset -c 2`) -> SMT sibling CPU 14
      * 6T pinned to CPUs 0..5 (`taskset -c 0-5`) -> SMT siblings CPUs 12..17
  - Records /proc/loadavg and all 24 CPUs' busy % for every attempt and block.
  - NEVER stops, pauses, kills, or re-nices any other process.
  - Any block failing the start precondition is SKIPPED and recorded, NEVER run under load.
"""
from __future__ import annotations

import argparse
import json
import math
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone, timedelta
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
KST = timezone(timedelta(hours=9))

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

LOAD_1M_LIMIT = 0.5
CPU_IDLE_BUSY_LIMIT_PCT = 5.0
WPD_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 1e-8]


def read_proc_stat() -> dict[int, tuple[int, int]]:
    out: dict[int, tuple[int, int]] = {}
    for line in Path("/proc/stat").read_text().splitlines():
        if line.startswith("cpu") and len(line) > 3 and line[3].isdigit():
            parts = line.split()
            cpu = int(parts[0][3:])
            vals = [int(x) for x in parts[1:]]
            idle = vals[3] + (vals[4] if len(vals) > 4 else 0)
            out[cpu] = (idle, sum(vals))
    return out


def sample_host_quiet(pinned_cpus: list[int], smt_siblings: list[int], window_s: float = 1.0) -> dict[str, Any]:
    s0 = read_proc_stat()
    load_start = Path("/proc/loadavg").read_text().strip()
    time.sleep(window_s)
    s1 = read_proc_stat()
    load_end = Path("/proc/loadavg").read_text().strip()
    load_1m = float(load_end.split()[0])
    busy_pct: dict[str, float] = {}
    for c in sorted(s0):
        di = s1[c][0] - s0[c][0]
        dt = s1[c][1] - s0[c][1]
        busy_pct[str(c)] = round(100.0 * (1.0 - di / max(dt, 1)), 2)

    sibling_max = max(busy_pct[str(c)] for c in smt_siblings)
    pinned_max = max(busy_pct[str(c)] for c in pinned_cpus)
    reasons = []
    if load_1m >= LOAD_1M_LIMIT:
        reasons.append(f"load_1m={load_1m:.2f} >= {LOAD_1M_LIMIT}")
    if sibling_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"max_smt_sibling_busy_pct={sibling_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if pinned_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"max_pinned_cpu_busy_pct={pinned_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")

    now = datetime.now(KST)
    return {
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "loadavg_window_start": load_start,
        "loadavg": load_end,
        "load_1m": load_1m,
        "pinned_cpus": pinned_cpus,
        "smt_siblings": smt_siblings,
        "max_pinned_cpu_busy_pct": pinned_max,
        "max_smt_sibling_busy_pct": sibling_max,
        "cpu_busy_pct": busy_pct,
        "quiet_ok": len(reasons) == 0,
        "fail_reasons": reasons,
    }


def interpolate_log_wall_vs_log_err(
    curve_a: list[tuple[float, float]], curve_b: list[tuple[float, float]]
) -> list[dict[str, Any]]:
    """Interpolate log(wall) against log(err) ONLY at errors reached by both methods."""
    a_sorted = sorted(curve_a, key=lambda p: p[0])
    b_sorted = sorted(curve_b, key=lambda p: p[0])
    lo = max(a_sorted[0][0], b_sorted[0][0])
    hi = min(a_sorted[-1][0], b_sorted[-1][0])
    if lo >= hi:
        return []

    def interp(pts: list[tuple[float, float]], err: float) -> float:
        le = math.log10(err)
        for i in range(len(pts) - 1):
            e0, w0 = pts[i]
            e1, w1 = pts[i + 1]
            if e0 <= err <= e1:
                le0, le1 = math.log10(e0), math.log10(e1)
                lw0, lw1 = math.log10(w0), math.log10(w1)
                t = (le - le0) / max(le1 - le0, 1e-30)
                return 10.0 ** (lw0 + t * (lw1 - lw0))
        raise ValueError("err outside range")

    targets = [10.0 ** (math.log10(lo) + i * (math.log10(hi) - math.log10(lo)) / 4.0) for i in range(5)]
    rows = []
    for err in targets:
        wa = interp(a_sorted, err)
        wb = interp(b_sorted, err)
        rows.append({
            "matched_rel_l2_err": err,
            "peer_6t_wall_s": wa,
            "rodas5p_1t_wall_s": wb,
            "rodas5p_over_peer_6t_speedup": wb / wa,
        })
    return rows


def main() -> int:
    parser = argparse.ArgumentParser(description="AF-3 strict quiet-host re-measurement orchestrator")
    parser.add_argument("--max-attempts", type=int, default=3, help="Precondition check attempts before leaving AF-3 open")
    parser.add_argument("--wait-seconds", type=float, default=10.0, help="Seconds between quiet-check attempts")
    parser.add_argument(
        "--append-existing",
        action="store_true",
        help="Preserve prior attempts from QUIET_PRECONDITION_ATTEMPTS.json and number new attempts sequentially",
    )
    args = parser.parse_args()

    out_file = HERE / "QUIET_PRECONDITION_ATTEMPTS.json"
    attempts: list[dict[str, Any]] = []
    if args.append_existing and out_file.is_file():
        prior = json.loads(out_file.read_text())
        attempts.extend(prior.get("attempts", []))
    start_idx = len(attempts) + 1
    quiet_6t_ok = False
    quiet_1t_ok = False

    for offset in range(args.max_attempts):
        idx = start_idx + offset
        snap_6t = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        snap_1t = {
            **snap_6t,
            "pinned_cpus": [2],
            "smt_siblings": [14],
            "max_pinned_cpu_busy_pct": snap_6t["cpu_busy_pct"]["2"],
            "max_smt_sibling_busy_pct": snap_6t["cpu_busy_pct"]["14"],
        }
        r1 = []
        if snap_1t["load_1m"] >= LOAD_1M_LIMIT:
            r1.append(f"load_1m={snap_1t['load_1m']:.2f} >= {LOAD_1M_LIMIT}")
        if snap_1t["max_smt_sibling_busy_pct"] >= CPU_IDLE_BUSY_LIMIT_PCT:
            r1.append(f"cpu14_busy_pct={snap_1t['max_smt_sibling_busy_pct']:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
        if snap_1t["max_pinned_cpu_busy_pct"] >= CPU_IDLE_BUSY_LIMIT_PCT:
            r1.append(f"cpu2_busy_pct={snap_1t['max_pinned_cpu_busy_pct']:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
        snap_1t["quiet_ok"] = len(r1) == 0
        snap_1t["fail_reasons"] = r1

        attempts.append({
            "attempt": idx,
            "block_scope_6t_and_mixed": {
                "timestamp_kst": snap_6t["timestamp_kst"],
                "loadavg": snap_6t["loadavg"],
                "load_1m": snap_6t["load_1m"],
                "pinned_cpus": snap_6t["pinned_cpus"],
                "smt_siblings": snap_6t["smt_siblings"],
                "max_pinned_cpu_busy_pct": snap_6t["max_pinned_cpu_busy_pct"],
                "max_smt_sibling_busy_pct": snap_6t["max_smt_sibling_busy_pct"],
                "quiet_ok": snap_6t["quiet_ok"],
                "fail_reasons": snap_6t["fail_reasons"],
            },
            "block_scope_1t": {
                "timestamp_kst": snap_1t["timestamp_kst"],
                "loadavg": snap_1t["loadavg"],
                "load_1m": snap_1t["load_1m"],
                "pinned_cpus": snap_1t["pinned_cpus"],
                "smt_siblings": snap_1t["smt_siblings"],
                "max_pinned_cpu_busy_pct": snap_1t["max_pinned_cpu_busy_pct"],
                "max_smt_sibling_busy_pct": snap_1t["max_smt_sibling_busy_pct"],
                "quiet_ok": snap_1t["quiet_ok"],
                "fail_reasons": snap_1t["fail_reasons"],
            },
            "all_24_cpu_busy_pct": snap_6t["cpu_busy_pct"],
        })
        if snap_6t["quiet_ok"]:
            quiet_6t_ok = True
        if snap_1t["quiet_ok"]:
            quiet_1t_ok = True
        if quiet_6t_ok and quiet_1t_ok:
            break
        if offset + 1 < args.max_attempts:
            time.sleep(args.wait_seconds)

    blocks_executed: dict[str, Any] = {}
    blocks_skipped: list[dict[str, Any]] = []

    runner_dir = ROOT / "benchmarks/adversarial_r2/rust_runner/target/measurement"
    rl_n13_bin = runner_dir / "rl_n13_eval"
    rl_n15_r2_bin = runner_dir / "rl_n15_eval_r2"

    # Block 1: RL-N13 (needs 6T + 1T quiet)
    pre_13 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    if pre_13["quiet_ok"]:
        proc = subprocess.run(["taskset", "-c", "0-5", str(rl_n13_bin)], capture_output=True, text=True, check=True)
        post_13 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        blocks_executed["RL-N13"] = {
            "status": "QUIET_PASS" if post_13["quiet_ok"] else "INVALIDATED_END_PRECONDITION_FAILED",
            "pre_host": pre_13,
            "post_host": post_13,
            "result": json.loads(proc.stdout),
        }
    else:
        blocks_skipped.append({"block": "RL-N13", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_13})

    # Block 2: RL-N15 (Peer 1T vs Peer 6T, 2 passes x cyclic rotation + WPD curve over rtol 1e-4..1e-8)
    pre_15 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    if pre_15["quiet_ok"]:
        passes = []
        for p_idx in range(2):
            order = ["peer_1t", "peer_6t"] if p_idx % 2 == 0 else ["peer_6t", "peer_1t"]
            p_res = {}
            for arm in order:
                cpus = "2" if arm.endswith("_1t") else "0-5"
                proc = subprocess.run(
                    ["taskset", "-c", cpus, str(rl_n15_r2_bin), "--arm", arm, "--rtol", "1e-6", "--warmups", "2", "--repeats", "7"],
                    capture_output=True, text=True, check=True,
                )
                p_res[arm] = json.loads(proc.stdout)
            passes.append(p_res)
        wpd_peer = []
        wpd_rod = []
        for rtol in WPD_RTOLS:
            for arm, cpus, dest in [("peer_6t", "0-5", wpd_peer), ("rodas5p_1t", "2", wpd_rod)]:
                proc = subprocess.run(
                    ["taskset", "-c", cpus, str(rl_n15_r2_bin), "--arm", arm, "--rtol", f"{rtol:.1e}", "--warmups", "2", "--repeats", "7"],
                    capture_output=True, text=True, check=True,
                )
                dest.append(json.loads(proc.stdout))
        post_15 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        p1_med = statistics.median([x["peer_1t"]["median_seconds"] for x in passes])
        p6_med = statistics.median([x["peer_6t"]["median_seconds"] for x in passes])
        matched = interpolate_log_wall_vs_log_err(
            [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_peer],
            [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_rod],
        )
        blocks_executed["RL-N15"] = {
            "status": "QUIET_PASS" if post_15["quiet_ok"] else "INVALIDATED_END_PRECONDITION_FAILED",
            "pre_host": pre_15,
            "post_host": post_15,
            "peer_1t_vs_6t_passes": passes,
            "peer_6t_over_1t_speedup": p1_med / p6_med,
            "wpd_peer_6t": wpd_peer,
            "wpd_rodas5p_1t": wpd_rod,
            "matched_error_comparison": matched,
        }
    else:
        blocks_skipped.append({"block": "RL-N15", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_15})

    # Block 3: RL-N1 (14 cells, 1T on CPU 2 / SMT sibling CPU 14)
    pre_n1 = sample_host_quiet([2], [14], window_s=1.0)
    if pre_n1["quiet_ok"]:
        with tempfile.TemporaryDirectory() as td:
            out_n1 = HERE / "RL_N1_QUIET_RERUN.json"
            proc = subprocess.run(
                [sys.executable, str(ROOT / "benchmarks/adversarial_r2/orchestrator/run_block_rotated.py"), "--out", str(out_n1)],
                cwd=str(ROOT), capture_output=True, text=True,
            )
            post_n1 = sample_host_quiet([2], [14], window_s=1.0)
            blocks_executed["RL-N1"] = {
                "status": "QUIET_PASS" if (proc.returncode == 0 and post_n1["quiet_ok"]) else "INVALIDATED_OR_ERROR",
                "returncode": proc.returncode,
                "pre_host": pre_n1,
                "post_host": post_n1,
                "output_file": str(out_n1.relative_to(ROOT)) if out_n1.is_file() else None,
            }
    else:
        blocks_skipped.append({"block": "RL-N1 (14 cells)", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_n1})

    receipt = {
        "schema": "vigilode.referee-exec-fix-20261208.af3-quiet-attempts.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-3",
        "governance": GOVERNANCE,
        "precondition": {
            "source": "research/referee_exec_20261207/RL-N1/PREREGISTRATION.md section 3; OWNER_QUESTIONS.md OQ-5 default",
            "load_1m_lt": LOAD_1M_LIMIT,
            "smt_sibling_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "pinned_cpu_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "processes_stopped_or_reniced": 0,
        },
        "attempts": attempts,
        "blocks_executed_count": len(blocks_executed),
        "blocks_skipped_count": len(blocks_skipped),
        "blocks_executed": blocks_executed,
        "blocks_skipped": blocks_skipped,
        "overall_status": "OPEN_AWAITING_QUIET_HOST" if blocks_skipped else "COMPLETED_QUIET_DIAGNOSTIC",
    }
    out_file = HERE / "QUIET_PRECONDITION_ATTEMPTS.json"
    out_file.write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({
        "overall_status": receipt["overall_status"],
        "attempts": len(attempts),
        "blocks_executed": len(blocks_executed),
        "blocks_skipped": len(blocks_skipped),
        "last_load_1m": attempts[-1]["block_scope_6t_and_mixed"]["load_1m"],
        "last_max_smt_busy_6t": attempts[-1]["block_scope_6t_and_mixed"]["max_smt_sibling_busy_pct"],
        "last_cpu14_busy_1t": attempts[-1]["block_scope_1t"]["max_smt_sibling_busy_pct"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
