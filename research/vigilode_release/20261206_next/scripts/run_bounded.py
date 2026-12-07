#!/usr/bin/env python3
"""Run a command under strict wall-clock timeout with subprocess-group termination,
fixed toolchain/thread env, explicit --env recording, and JSON receipt output."""
from __future__ import annotations

import argparse
import datetime
import gzip
import hashlib
import json
import os
import pathlib
import signal
import subprocess
import sys
import time

PRESERVED_TARGET = "/home/cosmosapjw/vigilode-preserved/20261206-release-next/target"
MAX_RAW_BYTES = 10 * 1024 * 1024


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--label", required=True)
    parser.add_argument("--cwd", required=True)
    parser.add_argument("--out-dir", required=True)
    parser.add_argument("--budget", type=float, required=True)
    parser.add_argument("--env", action="append", default=[], help="KEY=VALUE overrides")
    parser.add_argument("cmd", nargs=argparse.REMAINDER)
    args = parser.parse_args()

    cmd = args.cmd
    if cmd and cmd[0] == "--":
        cmd = cmd[1:]
    if not cmd:
        print("ERROR: command is required after --", file=sys.stderr)
        return 2

    out_dir = pathlib.Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    stdout_path = out_dir / f"{args.label}.stdout.log"
    stderr_path = out_dir / f"{args.label}.stderr.log"
    receipt_path = out_dir / f"{args.label}.receipt.json"

    fixed_env = {
        "CARGO_TARGET_DIR": PRESERVED_TARGET,
        "CARGO_BUILD_JOBS": "2",
        "RUST_TEST_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "CARGO_NET_OFFLINE": "true",
    }
    for item in args.env:
        if "=" not in item:
            print(f"ERROR: invalid --env {item}", file=sys.stderr)
            return 2
        k, v = item.split("=", 1)
        fixed_env[k] = v

    env = os.environ.copy()
    env.update(fixed_env)

    started_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    t0 = time.monotonic()
    timed_out = False
    with stdout_path.open("wb") as fout, stderr_path.open("wb") as ferr:
        proc = subprocess.Popen(
            cmd,
            cwd=args.cwd,
            env=env,
            stdout=fout,
            stderr=ferr,
            start_new_session=True,
        )
        try:
            exit_code = proc.wait(timeout=args.budget)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                exit_code = proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                exit_code = proc.wait()
    wall = time.monotonic() - t0
    finished_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    def finalize(p: pathlib.Path) -> dict[str, object]:
        raw = p.read_bytes()
        sha = sha256_bytes(raw)
        size = len(raw)
        if size > MAX_RAW_BYTES:
            gz = p.with_suffix(p.suffix + ".gz")
            with gzip.open(gz, "wb", compresslevel=6) as gzf:
                gzf.write(raw)
            p.unlink()
            return {
                "path": str(gz),
                "compressed": True,
                "uncompressed_bytes": size,
                "uncompressed_sha256": sha,
                "compressed_bytes": gz.stat().st_size,
            }
        return {
            "path": str(p),
            "compressed": False,
            "uncompressed_bytes": size,
            "uncompressed_sha256": sha,
        }

    out_meta = finalize(stdout_path)
    err_meta = finalize(stderr_path)
    receipt = {
        "label": args.label,
        "argv": cmd,
        "cwd": args.cwd,
        "env": fixed_env,
        "budget_seconds": args.budget,
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "wall_seconds": round(wall, 6),
        "exit_code": exit_code,
        "timed_out": timed_out,
        "stdout": out_meta,
        "stderr": err_meta,
    }
    receipt_path.write_text(json.dumps(receipt, indent=2) + "\n")
    print(
        json.dumps(
            {
                "label": args.label,
                "exit_code": exit_code,
                "timed_out": timed_out,
                "wall_seconds": round(wall, 6),
                "stdout_bytes": out_meta["uncompressed_bytes"],
                "stderr_bytes": err_meta["uncompressed_bytes"],
            }
        ),
        flush=True,
    )
    return 0 if (exit_code == 0 and not timed_out) else (124 if timed_out else exit_code)


if __name__ == "__main__":
    sys.exit(main())
