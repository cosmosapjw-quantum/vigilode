#!/usr/bin/env python3
"""Subprocess-tree-safe runner preserving full raw stdout/stderr, SHA256, UTC timings, exit/signal/timeout."""
import argparse
import hashlib
import json
import os
import signal
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

SENSITIVE_KEYS = ("TOKEN", "SECRET", "KEY", "PASSWORD", "AUTH", "COOKIE")

def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--cwd", required=True)
    ap.add_argument("--timeout", type=float, required=True)
    ap.add_argument("--out-prefix", required=True)
    ap.add_argument("--stage", required=True)
    ap.add_argument("--set-env", action="append", default=[])
    ap.add_argument("--unset-env", action="append", default=[])
    ap.add_argument("--copy-stdout-to", default=None)
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    args = ap.parse_args()

    cmd = args.cmd
    if cmd and cmd[0] == "--":
        cmd = cmd[1:]
    if not cmd:
        raise SystemExit("empty command")

    env = dict(os.environ)
    for k in args.unset_env:
        env.pop(k, None)
    for kv in args.set_env:
        k, v = kv.split("=", 1)
        env[k] = v

    sanitized_env = {
        k: env[k]
        for k in sorted(env)
        if k in (
            "RUSTUP_HOME", "RUSTUP_TOOLCHAIN", "CARGO_HOME", "CARGO_TARGET_DIR",
            "CARGO_BUILD_JOBS", "CARGO_NET_OFFLINE", "CARGO_TERM_COLOR",
            "RUST_TEST_THREADS", "RAYON_NUM_THREADS", "OMP_NUM_THREADS",
            "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS",
            "RUSTFLAGS", "RUSTDOCFLAGS", "LLVM_PROFILE_FILE", "VIGILODE_LLVM_BIN",
            "CARGO_PROFILE_DEV_DEBUG", "CARGO_PROFILE_TEST_DEBUG", "CARGO_INCREMENTAL",
        )
        and not any(s in k.upper() for s in SENSITIVE_KEYS)
    }

    prefix = Path(args.out_prefix)
    prefix.parent.mkdir(parents=True, exist_ok=True)
    stdout_p = Path(str(prefix) + ".stdout.log")
    stderr_p = Path(str(prefix) + ".stderr.log")
    receipt_p = Path(str(prefix) + ".receipt.json")

    start_utc = datetime.now(timezone.utc).isoformat()
    t0 = time.monotonic()
    timed_out = False
    exit_code = None
    term_signal = None

    with stdout_p.open("wb") as fout, stderr_p.open("wb") as ferr:
        proc = subprocess.Popen(
            cmd,
            cwd=args.cwd,
            env=env,
            stdout=fout,
            stderr=ferr,
            start_new_session=True,
        )
        try:
            rc = proc.wait(timeout=args.timeout)
            if rc < 0:
                term_signal = -rc
                exit_code = rc
            else:
                exit_code = rc
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait()
            rc = proc.returncode
            if rc is not None and rc < 0:
                term_signal = -rc
            exit_code = rc

    wall_s = time.monotonic() - t0
    end_utc = datetime.now(timezone.utc).isoformat()

    if args.copy_stdout_to and not timed_out and exit_code == 0:
        dst = Path(args.copy_stdout_to)
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(stdout_p.read_bytes())

    receipt = {
        "schema": "vigilode.full-release-gate.command-receipt.v1",
        "stage": args.stage,
        "argv": cmd,
        "cwd": args.cwd,
        "env": sanitized_env,
        "budget_seconds": args.timeout,
        "start_utc": start_utc,
        "end_utc": end_utc,
        "wall_seconds": round(wall_s, 6),
        "exit_code": exit_code,
        "signal": term_signal,
        "timed_out": timed_out,
        "stdout_path": str(stdout_p),
        "stdout_bytes": stdout_p.stat().st_size,
        "stdout_sha256": sha256_file(stdout_p),
        "stderr_path": str(stderr_p),
        "stderr_bytes": stderr_p.stat().st_size,
        "stderr_sha256": sha256_file(stderr_p),
    }
    if args.copy_stdout_to and Path(args.copy_stdout_to).is_file():
        dst = Path(args.copy_stdout_to)
        receipt["copied_stdout_path"] = str(dst)
        receipt["copied_stdout_sha256"] = sha256_file(dst)

    receipt_p.write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({
        "stage": args.stage,
        "exit_code": exit_code,
        "signal": term_signal,
        "timed_out": timed_out,
        "wall_seconds": round(wall_s, 3),
        "stdout_bytes": receipt["stdout_bytes"],
        "stderr_bytes": receipt["stderr_bytes"],
        "receipt": str(receipt_p),
    }))
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
