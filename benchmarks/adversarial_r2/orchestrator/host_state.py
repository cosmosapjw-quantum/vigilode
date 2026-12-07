#!/usr/bin/env python3
"""Host state recorder for VIGILODE-ADV-BENCH-R2-20261207 (RL-N12 B9 / D-07).

Samples `/proc/loadavg` and per-CPU `/proc/stat` busy percentages on the pinned
core (default CPU 2) and its SMT sibling (default CPU 14) across each timed block.
"""
from __future__ import annotations

import time
from dataclasses import dataclass
from pathlib import Path
from typing import Any


def read_loadavg() -> dict[str, Any]:
    raw = Path("/proc/loadavg").read_text().strip()
    parts = raw.split()
    return {
        "raw": raw,
        "load_1m": float(parts[0]),
        "load_5m": float(parts[1]),
        "load_15m": float(parts[2]),
        "runnable_total": parts[3],
    }


def read_cpu_ticks() -> dict[str, tuple[int, int]]:
    """Return map cpu_label -> (busy_ticks, total_ticks) from /proc/stat."""
    out: dict[str, tuple[int, int]] = {}
    for line in Path("/proc/stat").read_text().splitlines():
        if not line.startswith("cpu"):
            continue
        parts = line.split()
        label = parts[0]
        vals = [int(x) for x in parts[1:]]
        idle = vals[3] + (vals[4] if len(vals) > 4 else 0)
        total = sum(vals)
        out[label] = (total - idle, total)
    return out


def cpu_busy_pct(before: dict[str, tuple[int, int]], after: dict[str, tuple[int, int]], cpu_id: int) -> float | None:
    key = f"cpu{cpu_id}"
    if key not in before or key not in after:
        return None
    db = after[key][0] - before[key][0]
    dt = after[key][1] - before[key][1]
    if dt <= 0:
        return 0.0
    return 100.0 * float(db) / float(dt)


@dataclass
class HostBlockWindow:
    pinned_core: int = 2
    smt_sibling: int = 14
    t0: float = 0.0
    load_start: dict[str, Any] | None = None
    ticks_start: dict[str, tuple[int, int]] | None = None

    def start(self) -> "HostBlockWindow":
        self.t0 = time.monotonic()
        self.load_start = read_loadavg()
        self.ticks_start = read_cpu_ticks()
        return self

    def stop(self) -> dict[str, Any]:
        elapsed_s = time.monotonic() - self.t0
        load_end = read_loadavg()
        ticks_end = read_cpu_ticks()
        assert self.ticks_start is not None and self.load_start is not None
        pinned_pct = cpu_busy_pct(self.ticks_start, ticks_end, self.pinned_core)
        sibling_pct = cpu_busy_pct(self.ticks_start, ticks_end, self.smt_sibling)
        quiet_under_0_5 = (
            self.load_start["load_1m"] < 0.5
            and load_end["load_1m"] < 0.5
            and (sibling_pct is None or sibling_pct < 5.0)
        )
        return {
            "pinned_core": self.pinned_core,
            "smt_sibling": self.smt_sibling,
            "elapsed_s": elapsed_s,
            "load_start": self.load_start,
            "load_end": load_end,
            "pinned_core_busy_pct": pinned_pct,
            "smt_sibling_busy_pct": sibling_pct,
            "quiet_load_lt_0_5_and_sibling_idle": quiet_under_0_5,
        }


if __name__ == "__main__":
    import json

    w = HostBlockWindow().start()
    time.sleep(0.05)
    print(json.dumps(w.stop(), indent=2))
