#!/usr/bin/env python3
"""Thin wrapper for VIGILODE-ADV-BENCH-20261206 Julia 1.12.7 SciML runner.

Enforces:
  - Offline verified project environment (JULIA_PKG_OFFLINE=true)
  - Compiler flag symmetry: --optimize=3 --math-mode=ieee (strict IEEE, no fast-math)
  - Thread control: OPENBLAS_NUM_THREADS=1, OMP_NUM_THREADS=1, JULIA_NUM_THREADS=<threads>
  - True fresh-process CLOCK_MONOTONIC wall time in --mode cold
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

PRESERVED_DIR = Path(
    os.environ.get(
        "VIGILODE_ADV_PRESERVED_DIR",
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
    )
)
JULIA_BIN = (
    os.environ.get("JULIA_BIN")
    or shutil.which("julia")
    or "/home/cosmosapjw/.juliaup/bin/julia"
)
JULIA_PROJ = os.environ.get("JULIA_PROJ") or str(PRESERVED_DIR / "ext_env/julia_proj")
BENCH_JL = str(Path(__file__).resolve().parent / "julia_bench.jl")


def parse_flag(args: list[str], name: str) -> str | None:
    for idx, tok in enumerate(args):
        if tok == name and idx + 1 < len(args):
            return args[idx + 1]
    return None


def main() -> int:
    args = sys.argv[1:]
    mode = parse_flag(args, "--mode") or "solve"
    out_path = parse_flag(args, "--out")
    threads_arg = parse_flag(args, "--threads")
    num_threads = threads_arg or os.environ.get("JULIA_NUM_THREADS", "1")
    is_batch = parse_flag(args, "--batch") is not None

    env = os.environ.copy()
    env["JULIA_PKG_OFFLINE"] = "true"
    env["OPENBLAS_NUM_THREADS"] = "1"
    env["OMP_NUM_THREADS"] = "1"
    env["MKL_NUM_THREADS"] = "1"
    env["JULIA_NUM_THREADS"] = str(num_threads)

    cmd = [
        JULIA_BIN,
        f"--project={JULIA_PROJ}",
        "--startup-file=no",
        "--banner=no",
        "--optimize=3",
        "--math-mode=ieee",
        f"--threads={num_threads}",
        BENCH_JL,
        *args,
    ]

    t0_ns = time.monotonic_ns()
    proc = subprocess.run(cmd, env=env)
    cold_wall_s = (time.monotonic_ns() - t0_ns) / 1.0e9

    if proc.returncode != 0:
        return proc.returncode

    if mode == "cold" and not is_batch and out_path:
        p = Path(out_path)
        if p.is_file():
            doc = json.loads(p.read_text())
            doc["cold_process_seconds"] = cold_wall_s
            diag = doc.setdefault("diagnostics", {})
            diag["cold_wrapper_wall_seconds"] = cold_wall_s
            diag["cold_timing_scope"] = "os_process_spawn_to_exit_monotonic"
            tmp = p.with_suffix(p.suffix + f".tmp.{os.getpid()}")
            tmp.write_text(json.dumps(doc) + "\n")
            tmp.replace(p)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
