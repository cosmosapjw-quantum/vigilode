#!/usr/bin/env python3
"""Wrapper CLI for VIGILODE-ADV-BENCH-20261206 C SUNDIALS 6.4.1 runner.

Matches the exact common runner CLI & JSON schema in spec/EQUATIONS.md,
automatically injecting LD_PRELOAD=build/libmalloc_counter.so for --mode alloc
and --selftest alloc-positive, and timing independent OS process launches for
--mode cold.
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

RUNNER_DIR = Path(__file__).resolve().parent
BUILD_DIR = RUNNER_DIR / "build"
BIN_PATH = BUILD_DIR / "c_sundials_bench"
PRELOAD_PATH = BUILD_DIR / "libmalloc_counter.so"


def build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="C SUNDIALS 6.4.1 Benchmark Runner")
    p.add_argument("--fixtures", type=str, default=None, help="Path to spec_fixtures.json")
    p.add_argument(
        "--mode",
        type=str,
        default="solve",
        choices=["parity", "solve", "reuse", "cold", "alloc"],
        help="Execution mode",
    )
    p.add_argument("--case", type=str, default=None, help="Case ID (or 'all' in parity mode)")
    p.add_argument("--arm", type=str, default=None, help="Solver arm ID")
    p.add_argument("--rtol", type=float, default=1e-6, help="Relative tolerance")
    p.add_argument("--repeats", type=int, default=None, help="Retained timed repeats")
    p.add_argument("--warmups", type=int, default=None, help="Warmup runs")
    p.add_argument("--wall-cap", type=float, default=None, help="Per-solve wall-clock cap (seconds)")
    p.add_argument("--out", type=str, default=None, help="Output JSON path (default: stdout)")
    p.add_argument("--mol-dir", type=str, default=None, help="Exported Suite D mol_operators directory")
    p.add_argument(
        "--selftest",
        type=str,
        default=None,
        choices=["arkode-gamma", "alloc-positive"],
        help="Run built-in verification selftest",
    )
    return p


def ensure_built() -> None:
    if not BIN_PATH.is_file() or not PRELOAD_PATH.is_file():
        raise SystemExit(
            f"ERROR: c_runner binaries not built ({BIN_PATH}, {PRELOAD_PATH}). "
            f"Run {RUNNER_DIR / 'build.sh'} first."
        )


def run_cold_mode(args: argparse.Namespace) -> int:
    repeats = args.repeats if args.repeats is not None and args.repeats > 0 else 1
    cold_samples: list[float] = []
    last_payload: dict | None = None

    with tempfile.TemporaryDirectory(prefix="c_cold_") as td:
        for r in range(repeats):
            tmp_out = Path(td) / f"run_{r}.json"
            cmd = [
                str(BIN_PATH),
                "--mode", "cold",
                "--case", args.case,
                "--arm", args.arm,
                "--rtol", f"{args.rtol:.17g}",
                "--warmups", "0",
                "--repeats", "1",
                "--out", str(tmp_out),
            ]
            if args.fixtures:
                cmd += ["--fixtures", args.fixtures]
            if args.wall_cap is not None:
                cmd += ["--wall-cap", f"{args.wall_cap:.17g}"]
            if args.mol_dir:
                cmd += ["--mol-dir", args.mol_dir]

            t0 = time.perf_counter()
            proc = subprocess.run(cmd, check=False)
            dt = time.perf_counter() - t0
            if proc.returncode != 0:
                return proc.returncode
            payload = json.loads(tmp_out.read_text())
            cold_samples.append(dt)
            last_payload = payload
            if not payload.get("reached_t_end", False):
                break

    assert last_payload is not None
    last_payload["timed_samples_seconds"] = cold_samples
    if last_payload.get("reached_t_end", False):
        last_payload["cold_process_seconds"] = statistics.median(cold_samples)
    else:
        last_payload["cold_process_seconds"] = None
    diag = last_payload.setdefault("diagnostics", {})
    diag["cold_timing_scope"] = "full_os_subprocess_launch_setup_integration_output"
    diag["cold_repeats_completed"] = len(cold_samples)

    text = json.dumps(last_payload, indent=2) + "\n"
    if args.out and args.out != "-":
        Path(args.out).write_text(text)
    else:
        sys.stdout.write(text)
    return 0


def main() -> int:
    args = build_parser().parse_args()
    ensure_built()

    if args.selftest is None and args.mode == "cold":
        if not args.case or not args.arm:
            sys.stderr.write("ERROR: --case and --arm required for --mode cold\n")
            return 2
        return run_cold_mode(args)

    cmd = [str(BIN_PATH)]
    if args.selftest:
        cmd += ["--selftest", args.selftest]
        if args.fixtures:
            cmd += ["--fixtures", args.fixtures]
        if args.out:
            cmd += ["--out", args.out]
    else:
        cmd += ["--mode", args.mode]
        if args.fixtures:
            cmd += ["--fixtures", args.fixtures]
        if args.case:
            cmd += ["--case", args.case]
        if args.arm:
            cmd += ["--arm", args.arm]
        if args.mode != "parity":
            cmd += ["--rtol", f"{args.rtol:.17g}"]
        if args.repeats is not None:
            cmd += ["--repeats", str(args.repeats)]
        if args.warmups is not None:
            cmd += ["--warmups", str(args.warmups)]
        if args.wall_cap is not None:
            cmd += ["--wall-cap", f"{args.wall_cap:.17g}"]
        if args.mol_dir:
            cmd += ["--mol-dir", args.mol_dir]
        if args.out:
            cmd += ["--out", args.out]

    env = os.environ.copy()
    need_preload = (args.selftest == "alloc-positive") or (args.selftest is None and args.mode == "alloc")
    if need_preload:
        prev = env.get("LD_PRELOAD", "")
        env["LD_PRELOAD"] = f"{PRELOAD_PATH}:{prev}" if prev else str(PRELOAD_PATH)

    proc = subprocess.run(cmd, env=env, check=False)
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
