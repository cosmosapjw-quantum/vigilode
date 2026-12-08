#!/usr/bin/env python3
"""AF-5 Attempt 3 quiet-host paired timing orchestrator aligned with docs/TIMING_DESIGN_CONTRACT.md (L-0025).

Executes S=8 independent OS process sessions of `af5_mass_quiet_session` pinned to CPU 2
(`taskset -c 2`) across C=5 representative Attempt 3 mass-DAE cells (n in {36, 52, 112, 175, 224})
with 2 warmups + P=21 seeded randomized AB/BA pairs per session-cell ONLY when the strict
Revision-1 quiet precondition holds at start and end of every session:
  - 1-minute load < 0.5 (from /proc/loadavg)
  - CPU 2 (pinned) and CPU 14 (SMT sibling) < 5.0% busy over a 1.0 s /proc/stat window.
NEVER stops, pauses, kills, or re-nices any other process, and NEVER runs timed sessions under load.
"""
from __future__ import annotations

import argparse
import json
import math
import statistics
import subprocess
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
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
PINNED_CPU = 2
SMT_SIBLING_CPU = 14
SESSIONS_S = 8
WARMUPS = 2
PAIRS_P = 21
RTOL = "1e-6"
TARGET_CASES = [
    "CM2R3_linear_semiexplicit_s3",
    "CM4R3a_rd_dirichlet_alg_n52",
    "CM4R3b_rd_dirichlet_alg_n112",
    "CM5R3_p1fem_heat_multimode_n175",
    "CM4R3c_rd_dirichlet_alg_n224",
]
SPEEDUP_LCL_TARGET = 1.15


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


def sample_host_quiet(window_s: float = 1.0) -> dict[str, Any]:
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

    pinned_busy = busy_pct[str(PINNED_CPU)]
    sibling_busy = busy_pct[str(SMT_SIBLING_CPU)]
    reasons = []
    if load_1m >= LOAD_1M_LIMIT:
        reasons.append(f"load_1m={load_1m:.2f} >= {LOAD_1M_LIMIT}")
    if pinned_busy >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"cpu{PINNED_CPU}_busy_pct={pinned_busy:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if sibling_busy >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"cpu{SMT_SIBLING_CPU}_busy_pct={sibling_busy:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")

    now = datetime.now(KST)
    return {
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "loadavg_window_start": load_start,
        "loadavg": load_end,
        "load_1m": load_1m,
        "pinned_cpus": [PINNED_CPU],
        "smt_siblings": [SMT_SIBLING_CPU],
        "pinned_cpu_busy_pct": pinned_busy,
        "smt_sibling_busy_pct": sibling_busy,
        "all_24_cpu_busy_pct": busy_pct,
        "quiet_ok": len(reasons) == 0,
        "fail_reasons": reasons,
    }


def summarize_sessions(valid_sessions: list[dict[str, Any]]) -> dict[str, Any]:
    per_case: dict[str, dict[str, Any]] = {}
    corpus_session_geo_logs: list[float] = []
    for sess in valid_sessions:
        logs = [float(c["session_median_log_speedup"]) for c in sess["result"]["cases"]]
        corpus_session_geo_logs.append(statistics.mean(logs))

    for cid in TARGET_CASES:
        med_logs = []
        for sess in valid_sessions:
            match = next(c for c in sess["result"]["cases"] if c["case"] == cid)
            med_logs.append(float(match["session_median_log_speedup"]))
        med_logs.sort()
        lcl = math.exp(med_logs[0])
        ucl = math.exp(med_logs[-1])
        med = math.exp(statistics.median(med_logs))
        per_case[cid] = {
            "sessions": len(med_logs),
            "median_speedup": med,
            "exact_binomial_lcl": lcl,
            "exact_binomial_ucl": ucl,
            "passes_1_15_lcl": lcl >= SPEEDUP_LCL_TARGET,
        }

    corpus_session_geo_logs.sort()
    corpus_lcl = math.exp(corpus_session_geo_logs[0])
    corpus_ucl = math.exp(corpus_session_geo_logs[-1])
    corpus_med = math.exp(statistics.median(corpus_session_geo_logs))
    cells_passing = sum(1 for v in per_case.values() if v["passes_1_15_lcl"])
    return {
        "valid_sessions": len(valid_sessions),
        "simultaneous_exact_coverage_min": 1.0 - len(TARGET_CASES) * 2.0 * (0.5 ** len(valid_sessions)),
        "per_case": per_case,
        "cells_passing_1_15_lcl": cells_passing,
        "corpus_geo_mean_median_speedup": corpus_med,
        "corpus_geo_mean_exact_lcl": corpus_lcl,
        "corpus_geo_mean_exact_ucl": corpus_ucl,
        "meets_diagnostic_target": cells_passing >= 4 and corpus_lcl >= SPEEDUP_LCL_TARGET,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--corpus", type=Path, default=HERE / "confirmatory/corpus.json")
    parser.add_argument("--max-attempts", type=int, default=2)
    parser.add_argument("--wait-seconds", type=float, default=5.0)
    args = parser.parse_args()

    attempts: list[dict[str, Any]] = []
    quiet_ready = False
    for idx in range(1, args.max_attempts + 1):
        snap = sample_host_quiet(window_s=1.0)
        attempts.append({"attempt": idx, **snap})
        if snap["quiet_ok"]:
            quiet_ready = True
            break
        if idx < args.max_attempts:
            time.sleep(args.wait_seconds)

    runner_bin = ROOT / "benchmarks/adversarial_r2/rust_runner/target/measurement/af5_mass_quiet_session"
    sessions_executed: list[dict[str, Any]] = []
    sessions_skipped: list[dict[str, Any]] = []

    if quiet_ready and args.corpus.is_file() and runner_bin.is_file():
        for s_idx in range(SESSIONS_S):
            pre = sample_host_quiet(window_s=1.0)
            if not pre["quiet_ok"]:
                sessions_skipped.append(
                    {"session_index": s_idx, "status": "SKIPPED_PRECONDITION_FAILED", "host": pre}
                )
                break
            proc = subprocess.run(
                [
                    "taskset",
                    "-c",
                    str(PINNED_CPU),
                    str(runner_bin),
                    "--corpus",
                    str(args.corpus),
                    "--session-index",
                    str(s_idx),
                    "--pairs",
                    str(PAIRS_P),
                    "--warmups",
                    str(WARMUPS),
                    "--rtol",
                    RTOL,
                    "--cases",
                    ",".join(TARGET_CASES),
                ],
                capture_output=True,
                text=True,
                check=True,
            )
            post = sample_host_quiet(window_s=1.0)
            sessions_executed.append(
                {
                    "session_index": s_idx,
                    "status": "QUIET_PASS" if post["quiet_ok"] else "INVALIDATED_END_PRECONDITION_FAILED",
                    "pre_host": pre,
                    "post_host": post,
                    "result": json.loads(proc.stdout),
                }
            )
            if not post["quiet_ok"]:
                break
    else:
        reason = (
            "PRECONDITION_FAILED"
            if not quiet_ready
            else ("MISSING_CORPUS" if not args.corpus.is_file() else "MISSING_RUNNER_BIN")
        )
        sessions_skipped.append({"session_index": 0, "status": f"SKIPPED_{reason}", "host": attempts[-1]})

    valid_sessions = [s for s in sessions_executed if s["status"] == "QUIET_PASS"]
    completed = len(valid_sessions) == SESSIONS_S
    summary = summarize_sessions(valid_sessions) if completed else None

    receipt = {
        "schema": "vigilode.af5.quiet-paired-timing-attempts.v2",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "protocol_id": "QUIET-TIMING-AF5-MASS-FAST-R3-20261208",
        "governance": GOVERNANCE,
        "precondition": {
            "load_1m_lt": LOAD_1M_LIMIT,
            "pinned_cpu": PINNED_CPU,
            "smt_sibling_cpu": SMT_SIBLING_CPU,
            "cpu_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "processes_stopped_or_reniced": 0,
        },
        "attempts": attempts,
        "sessions_required": SESSIONS_S,
        "sessions_valid_count": len(valid_sessions),
        "sessions_executed": sessions_executed,
        "sessions_skipped": sessions_skipped,
        "summary": summary,
        "overall_status": "COMPLETED_QUIET_PAIRED_DIAGNOSTIC" if completed else "OPEN_AWAITING_QUIET_HOST",
    }
    out_file = HERE / "QUIET_PAIRED_TIMING_ATTEMPTS_R3.json"
    out_file.write_text(json.dumps(receipt, indent=2) + "\n")
    print(
        json.dumps(
            {
                "overall_status": receipt["overall_status"],
                "attempts": len(attempts),
                "sessions_valid_count": len(valid_sessions),
                "last_load_1m": attempts[-1]["load_1m"],
                "last_cpu2_busy_pct": attempts[-1]["pinned_cpu_busy_pct"],
                "last_cpu14_busy_pct": attempts[-1]["smt_sibling_busy_pct"],
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
