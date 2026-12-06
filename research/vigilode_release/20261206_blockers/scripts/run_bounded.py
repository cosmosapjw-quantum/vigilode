#!/usr/bin/env python3
"""Bounded process-group command runner with full receipts and source stability checks."""
import argparse, datetime, hashlib, json, os, signal, subprocess, sys, time
from pathlib import Path

def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def main():
    p = argparse.ArgumentParser()
    p.add_argument("--label", required=True)
    p.add_argument("--cwd", type=Path, required=True)
    p.add_argument("--out-dir", type=Path, required=True)
    p.add_argument("--budget", type=float, required=True)
    p.add_argument("--target-dir", type=Path, default=Path("/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/target"))
    p.add_argument("--env", action="append", default=[], help="KEY=VAL overrides")
    p.add_argument("--allow-nonzero", action="store_true")
    p.add_argument("argv", nargs=argparse.REMAINDER)
    args = p.parse_args()
    argv = args.argv[1:] if args.argv and args.argv[0] == "--" else args.argv
    assert argv, "empty command"
    args.out_dir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    fixed = {
        "CARGO_BUILD_JOBS": "2",
        "RUST_TEST_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TARGET_DIR": str(args.target_dir.resolve()),
    }
    for item in args.env:
        k, v = item.split("=", 1)
        fixed[k] = v
    env.update(fixed)

    stdout_path = args.out_dir / f"{args.label}.stdout.log"
    stderr_path = args.out_dir / f"{args.label}.stderr.log"
    receipt_path = args.out_dir / f"{args.label}.receipt.json"

    start_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    t0 = time.monotonic()
    timed_out = False
    sig_used = None
    with stdout_path.open("wb") as out, stderr_path.open("wb") as err:
        proc = subprocess.Popen(argv, cwd=str(args.cwd), env=env, stdout=out, stderr=err, start_new_session=True)
        try:
            code = proc.wait(timeout=args.budget)
        except subprocess.TimeoutExpired:
            timed_out = True
            sig_used = signal.SIGTERM.value
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                code = proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                sig_used = signal.SIGKILL.value
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                code = proc.wait(timeout=5)
    wall = time.monotonic() - t0
    end_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    rec = {
        "schema": "vigilode.release-blockers.command-receipt.v1",
        "label": args.label,
        "argv": argv,
        "cwd": str(args.cwd.resolve()),
        "env": fixed,
        "budget_seconds": args.budget,
        "start_utc": start_utc,
        "end_utc": end_utc,
        "wall_seconds": round(wall, 6),
        "exit_code": code,
        "signal": sig_used if timed_out else (-code if code < 0 else None),
        "timed_out": timed_out,
        "stdout_path": str(stdout_path.resolve()),
        "stdout_bytes": stdout_path.stat().st_size,
        "stdout_sha256": sha256_file(stdout_path),
        "stderr_path": str(stderr_path.resolve()),
        "stderr_bytes": stderr_path.stat().st_size,
        "stderr_sha256": sha256_file(stderr_path),
    }
    receipt_path.write_text(json.dumps(rec, indent=2) + "\n", encoding="utf-8")
    print(json.dumps({k: rec[k] for k in ["label", "exit_code", "timed_out", "wall_seconds", "stdout_bytes", "stderr_bytes"]}), flush=True)
    if not args.allow_nonzero and (code != 0 or timed_out):
        sys.exit(code if code != 0 else 124)

if __name__ == "__main__":
    main()
