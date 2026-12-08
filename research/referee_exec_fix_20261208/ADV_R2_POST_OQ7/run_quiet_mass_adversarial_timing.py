#!/usr/bin/env python3
"""Turnkey quiet-host rotated 9-arm Mass-DAE adversarial timing runner (Post-OQ-7).

Enforces the strict Revision-1 quiet precondition (OQ-5):
  - 1-minute load < 0.5 at cell start AND cell end (from /proc/loadavg);
  - Pinned CPU 2 and SMT sibling CPU 14 < 5.0% busy over a 1.0 s /proc/stat sample
    at cell start AND cell end;
  - NEVER stops, pauses, kills, or re-nices any other process;
  - NEVER executes timed passes under load.

When the host is quiet, runs `run_rotated_cell` (2 passes x cyclic 9-arm rotation x
2 warmups + 7 retained repeats on `taskset -c 2`) across E1, E2, E3 x rtol in {1e-4, 1e-6, 1e-8}
and writes `QUIET_MASS_ADVERSARIAL_TIMING.json`.
"""
from __future__ import annotations

import argparse
import json
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
R2_ROOT = ROOT / "benchmarks/adversarial_r2"
PRESERVED = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
FIXTURES_PATH = PRESERVED / "spec_fixtures.json"
FROZEN_REFS_PATH = PRESERVED / "references/REFERENCES.json"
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

MASS_CASES = [
    "E1_robertson_dae",
    "E2_akzo_nobel_dae",
    "E3_transistor_amplifier_dae",
]
MASS_TIMING_RTOLS = [1.0e-4, 1.0e-6, 1.0e-8]
MASS_ARMS = [
    "vigilode_reg_mass_fast",
    "vigilode_rodas5p_mass",
    "diffsol_bdf_mass",
    "ida_dense",
    "radau5_mass",
    "rodas_mass",
    "julia_rodas5p_mass",
    "julia_radauiia5_mass",
    "julia_fbdf_mass",
]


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


def max_rel_err_states(states: list[list[float]], ref_states: list[list[float]]) -> float | None:
    if not states or not ref_states:
        return None
    if len(states) == len(ref_states):
        s_a, s_b = states, ref_states
    else:
        s_a, s_b = [states[-1]], [ref_states[-1]]
    denom = max(1.0, max(abs(x) for r in s_b for x in r))
    num = max(abs(a - b) for r1, r2 in zip(s_a, s_b) for a, b in zip(r1, r2))
    return num / denom


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--max-attempts", type=int, default=1)
    parser.add_argument("--wait-seconds", type=float, default=10.0)
    parser.add_argument("--append-existing", action="store_true")
    args = parser.parse_args()

    out_path = HERE / "QUIET_MASS_ADVERSARIAL_TIMING.json"
    attempts: list[dict[str, Any]] = []
    if args.append_existing and out_path.is_file():
        prior = json.loads(out_path.read_text())
        attempts.extend(prior.get("attempts", []))
    start_idx = len(attempts) + 1

    quiet_ready = False
    for offset in range(args.max_attempts):
        idx = start_idx + offset
        snap = sample_host_quiet(window_s=1.0)
        attempts.append({"attempt": idx, **snap})
        if snap["quiet_ok"]:
            quiet_ready = True
            break
        if offset + 1 < args.max_attempts:
            time.sleep(args.wait_seconds)

    cells_executed: list[dict[str, Any]] = []
    cells_skipped: list[dict[str, Any]] = []

    if quiet_ready:
        sys.path.insert(0, str(R2_ROOT / "orchestrator"))
        from run_block_rotated import run_rotated_cell  # noqa: E402

        refs_doc = json.loads(FROZEN_REFS_PATH.read_text())
        refs_by_case = refs_doc.get("cases", refs_doc)

        for cid in MASS_CASES:
            ref_entry = refs_by_case.get(cid, {})
            ref_states = ref_entry.get("states") or ref_entry.get("ref_states") or []
            for rtol in MASS_TIMING_RTOLS:
                pre = sample_host_quiet(window_s=1.0)
                if not pre["quiet_ok"]:
                    cells_skipped.append({
                        "case_id": cid,
                        "rtol": rtol,
                        "status": "SKIPPED_PRECONDITION_FAILED",
                        "host": pre,
                    })
                    continue
                cell = run_rotated_cell(
                    R2_ROOT, FIXTURES_PATH, cid, rtol, MASS_ARMS, passes=2, warmups=2, repeats=7
                )
                post = sample_host_quiet(window_s=1.0)
                arm_errors = {}
                for pr in cell["pass_records"]:
                    for arm, ad in pr["arms"].items():
                        if arm not in arm_errors:
                            arm_errors[arm] = max_rel_err_states(ad.get("states") or [], ref_states)
                        ad.pop("states", None)
                quiet_both = (
                    pre["quiet_ok"]
                    and post["quiet_ok"]
                    and all(pr["host_state"]["quiet_load_lt_0_5_and_sibling_idle"] for pr in cell["pass_records"])
                )
                cells_executed.append({
                    "case_id": cid,
                    "rtol": rtol,
                    "status": "QUIET_PASS" if quiet_both else "INVALIDATED_BUSY_DURING_CELL",
                    "pre_host": pre,
                    "post_host": post,
                    "arm_rel_errors": arm_errors,
                    "summary": cell["summary"],
                    "pass_host_states": [pr["host_state"] for pr in cell["pass_records"]],
                })
    else:
        for cid in MASS_CASES:
            for rtol in MASS_TIMING_RTOLS:
                cells_skipped.append({
                    "case_id": cid,
                    "rtol": rtol,
                    "status": "SKIPPED_PRECONDITION_FAILED",
                    "host": attempts[-1],
                })

    valid_cells = [c for c in cells_executed if c["status"] == "QUIET_PASS"]
    total_target_cells = len(MASS_CASES) * len(MASS_TIMING_RTOLS)
    completed = len(valid_cells) == total_target_cells

    doc = {
        "schema": "vigilode.referee-exec-fix-20261208.quiet-mass-adversarial-timing.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "governance": GOVERNANCE,
        "protocol": {
            "cases": MASS_CASES,
            "rtols": MASS_TIMING_RTOLS,
            "arms": MASS_ARMS,
            "passes": 2,
            "warmups": 2,
            "repeats": 7,
            "pinned_cpu": PINNED_CPU,
            "smt_sibling_cpu": SMT_SIBLING_CPU,
        },
        "precondition": {
            "load_1m_lt": LOAD_1M_LIMIT,
            "pinned_cpu_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "smt_sibling_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "processes_stopped_or_reniced": 0,
        },
        "attempts": attempts,
        "cells_required": total_target_cells,
        "cells_valid_count": len(valid_cells),
        "cells_executed_count": len(cells_executed),
        "cells_skipped_count": len(cells_skipped),
        "cells_executed": cells_executed,
        "cells_skipped": cells_skipped,
        "overall_status": "COMPLETED_QUIET_ADVERSARIAL_TIMING" if completed else "OPEN_AWAITING_QUIET_HOST",
    }
    out_path.write_text(json.dumps(doc, indent=2) + "\n")
    print(json.dumps({
        "overall_status": doc["overall_status"],
        "attempts": len(attempts),
        "cells_valid_count": len(valid_cells),
        "cells_skipped_count": len(cells_skipped),
        "last_load_1m": attempts[-1]["load_1m"],
        "last_cpu2_busy_pct": attempts[-1]["pinned_cpu_busy_pct"],
        "last_cpu14_busy_pct": attempts[-1]["smt_sibling_busy_pct"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
