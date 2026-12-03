#!/usr/bin/env python3
"""Execution wrapper that logs exact provenance and resource metrics to EXECUTIONS.jsonl."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import time


ROOT = Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
RESULTS = ROOT / "research/vigilode_rdi/local_benchmark/runtime/results"
LOGS = RESULTS / "logs"
LEDGER = RESULTS / "EXECUTIONS.jsonl"
MASTER_BUDGET = RESULTS / "MASTER_BUDGET.json"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str | None:
    if not path.is_file():
        return None
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def git_out(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()


def env_versions() -> dict[str, str]:
    out: dict[str, str] = {"python": sys.version.split()[0]}
    for key, cmd in (
        ("rustc", ["rustc", "--version"]),
        ("cargo", ["cargo", "--version"]),
        ("gcc", ["gcc", "--version"]),
    ):
        try:
            out[key] = subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL).splitlines()[0].strip()
        except Exception:
            out[key] = "unavailable"
    try:
        import numpy, scipy
        out["numpy"] = numpy.__version__
        out["scipy"] = scipy.__version__
    except Exception:
        pass
    return out


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--step", required=True)
    parser.add_argument("--binary", default=None)
    parser.add_argument("--cwd", default=str(ROOT))
    parser.add_argument("cmd", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    argv = list(args.cmd)
    if argv and argv[0] == "--":
        argv = argv[1:]
    if not argv:
        raise SystemExit("exec_logger: empty command")

    LOGS.mkdir(parents=True, exist_ok=True)
    budget = json.loads(MASTER_BUDGET.read_text()) if MASTER_BUDGET.exists() else None

    started_utc = datetime.now(timezone.utc).isoformat()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    t0 = time.monotonic()
    proc = subprocess.run(argv, cwd=args.cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
    wall = time.monotonic() - t0
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    finished_utc = datetime.now(timezone.utc).isoformat()

    safe = "".join(c if c.isalnum() or c in "-_" else "_" for c in args.step)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out_path = LOGS / f"{stamp}_{safe}.stdout"
    err_path = LOGS / f"{stamp}_{safe}.stderr"
    out_path.write_bytes(proc.stdout)
    err_path.write_bytes(proc.stderr)

    rem = (budget["deadline_epoch"] - time.time()) if budget else None
    rec = {
        "step": args.step,
        "argv": argv,
        "cwd": str(Path(args.cwd).resolve()),
        "head_commit": git_out("rev-parse", "HEAD"),
        "head_tree": git_out("rev-parse", "HEAD^{tree}"),
        "branch": git_out("symbolic-ref", "--short", "HEAD"),
        "binary": args.binary,
        "binary_sha256": sha256_file(Path(args.binary)) if args.binary else None,
        "env_versions": env_versions(),
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "wall_seconds": round(wall, 6),
        "cpu_user_sys_seconds": round((after.ru_utime - before.ru_utime) + (after.ru_stime - before.ru_stime), 6),
        "children_maxrss_kib": after.ru_maxrss,
        "exit_code": proc.returncode,
        "stdout_path": str(out_path.relative_to(ROOT)),
        "stdout_sha256": sha256_bytes(proc.stdout),
        "stdout_bytes": len(proc.stdout),
        "stderr_path": str(err_path.relative_to(ROOT)),
        "stderr_sha256": sha256_bytes(proc.stderr),
        "stderr_bytes": len(proc.stderr),
        "budget_remaining_seconds": round(rem, 3) if rem is not None else None,
    }
    with LEDGER.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")

    if proc.stdout:
        sys.stdout.buffer.write(proc.stdout[-4000:])
    if proc.stderr:
        sys.stderr.buffer.write(proc.stderr[-4000:])
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
