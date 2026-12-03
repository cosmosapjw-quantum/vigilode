#!/usr/bin/env python3
"""Record a point-in-time host contention snapshot into HOST_CONTENTION.json."""
from __future__ import annotations

from datetime import datetime, timezone
import json
import os
from pathlib import Path
import subprocess
import sys


ROOT = Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
RESULTS = ROOT / "research/vigilode_rdi/local_benchmark/runtime/results"
OUT = RESULTS / "HOST_CONTENTION.json"


def read_text_opt(path: str) -> str | None:
    p = Path(path)
    try:
        return p.read_text().strip()
    except OSError:
        return None


def top_cpu_procs() -> list[dict[str, str]]:
    out = subprocess.check_output(
        ["ps", "-eo", "pid,psr,pcpu,pmem,stat,comm,args", "--sort=-pcpu"],
        text=True,
    )
    rows = []
    for line in out.splitlines()[1:16]:
        parts = line.split(None, 6)
        if len(parts) >= 6:
            rows.append(
                {
                    "pid": parts[0],
                    "psr": parts[1],
                    "pcpu": parts[2],
                    "pmem": parts[3],
                    "stat": parts[4],
                    "comm": parts[5],
                    "args": (parts[6] if len(parts) > 6 else "")[:200],
                }
            )
    return rows


def main() -> int:
    phase = sys.argv[1] if len(sys.argv) > 1 else "snapshot"
    load1, load5, load15 = os.getloadavg()
    procs = top_cpu_procs()
    cpu0_busy = [p for p in procs if p["psr"] in ("0", "12") and float(p["pcpu"]) >= 1.0]
    snap = {
        "phase": phase,
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "timing_core": 0,
        "smt_siblings": read_text_opt("/sys/devices/system/cpu/cpu0/topology/thread_siblings_list"),
        "cpu_count": os.cpu_count(),
        "load_average_1m_5m_15m": [round(load1, 3), round(load5, 3), round(load15, 3)],
        "cpu0_governor": read_text_opt("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor"),
        "cpu0_cur_freq_khz": read_text_opt("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq"),
        "cpu12_cur_freq_khz": read_text_opt("/sys/devices/system/cpu/cpu12/cpufreq/scaling_cur_freq"),
        "active_cpu_ge_10pct_count": sum(1 for p in procs if float(p["pcpu"]) >= 10.0),
        "cpu0_or_sibling12_busy_procs": cpu0_busy,
        "top_cpu_processes": procs,
    }
    if OUT.exists():
        doc = json.loads(OUT.read_text())
    else:
        doc = {
            "schema": "RDI-local-host-contention-v1",
            "timing_authority": "diagnostic_only_host_not_exclusively_isolated",
            "policy": "never kill or alter unrelated host processes; record contention before and after campaigns",
            "snapshots": [],
        }
    doc["snapshots"].append(snap)
    tmp = OUT.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(doc, indent=2, allow_nan=False) + "\n")
    tmp.replace(OUT)
    print(json.dumps({"phase": phase, "load": snap["load_average_1m_5m_15m"], "active_ge_10pct": snap["active_cpu_ge_10pct_count"]}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
