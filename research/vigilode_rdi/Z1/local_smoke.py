#!/usr/bin/env python3
"""Execute four bounded handoff checks against the published measurement binary.

This is a reproducibility/typed-failure smoke, not a performance experiment or
full solver qualification. It writes all raw observations to a fresh directory.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time


ROOT = Path(__file__).resolve().parents[3]


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def dump(path: Path, data: object) -> None:
    path.write_text(json.dumps(data, indent=2, allow_nan=False) + "\n")


def git(*args: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(ROOT), *args])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--core", default=0, type=int)
    args = parser.parse_args()
    if git("rev-parse", "HEAD").decode().strip() != args.source_commit:
        raise RuntimeError("Worktree HEAD differs from the requested exact source")
    if args.core not in os.sched_getaffinity(0):
        raise RuntimeError("Requested core is unavailable")
    args.output.mkdir(parents=True, exist_ok=False)
    decision = json.loads((ROOT / "research/vigilode_rdi/Z1/FINAL_DECISION.json").read_text())
    expected = decision["reproducibility"]["native_binary_sha256"]
    observed = sha(args.binary.read_bytes())
    if observed != expected:
        dump(args.output / "IDENTITY_FAILURE.json", {"expected": expected, "observed": observed})
        raise RuntimeError("Published native measurement binary identity mismatch")
    sys.path.insert(0, str(ROOT / "research/vigilode_rdi/V1"))
    from checks import observe
    references = json.loads((ROOT / "research/vigilode_rdi/V1/REFERENCES.json").read_text())["cases"]
    env = dict(os.environ, OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1", RAYON_NUM_THREADS="1", PYTHONDONTWRITEBYTECODE="1")
    specifications = [
        ("k1_dense_h01", ["solve", "H01", "k1", "1e-8"], "complete"),
        ("ark548_h01", ["solve", "H01", "ark548", "1e-8"], "complete"),
        ("unsupported_time_varying_g", ["solve", "H06", "k1", "1e-6"], "unsupported"),
        ("singular_shift_rejection", ["singular"], "typed_rejection"),
    ]
    started = datetime.now(timezone.utc).isoformat()
    rows = []
    for label, command, expectation in specifications:
        argv = ["taskset", "-c", str(args.core), "prlimit", "--as=8589934592:8589934592", "timeout", "--signal=TERM", "--kill-after=5s", "120s", str(args.binary.resolve()), *command]
        t0 = time.monotonic()
        outer_failure = None
        try:
            process = subprocess.run(argv, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=130, check=False)
        except subprocess.TimeoutExpired as exc:
            process = subprocess.CompletedProcess(argv, 124, exc.stdout or b"", exc.stderr or b"")
            outer_failure = "outer 130-second subprocess timeout"
        except OSError as exc:
            process = subprocess.CompletedProcess(argv, 127, b"", str(exc).encode())
            outer_failure = "process could not start"
        elapsed = time.monotonic() - t0
        (args.output / (label + ".stdout")).write_bytes(process.stdout)
        (args.output / (label + ".stderr")).write_bytes(process.stderr)
        row = {"label": label, "argv": argv, "expectation": expectation, "exit_code": process.returncode, "process_wall_seconds": elapsed, "stdout_sha256": sha(process.stdout), "stderr_sha256": sha(process.stderr)}
        if outer_failure is not None:
            row["execution_failure"] = outer_failure
        try:
            native = json.loads(process.stdout)
            row["native_status"] = native.get("status")
            if expectation == "complete":
                measurement = observe(native, references["H01"])
                row["independent_observation"] = measurement
                row["passed"] = process.returncode == 0 and measurement.get("status") == "VERIFIED" and measurement["targets"]["1e-06"]
                row["criterion"] = "complete exact clock/shape/initial; finite full trajectory; E+d<=1e-6; d<=1e-8"
                if label == "k1_dense_h01":
                    extra = native.get("extra", {})
                    observation = extra.get("observation", {})
                    terminal = references["H01"]["T"]
                    dense_valid = (
                        observation.get("policy") == "frozen H2 cubic dense evaluation after endpoint-only integration"
                        and observation.get("integration_output_schedule") == [0.0, terminal]
                        and observation.get("native_observed_times") == [0.0, terminal]
                        and observation.get("native_final_t") == terminal
                        and extra.get("output_clipped_steps") == 0
                    )
                    row["frozen_dense_observer"] = {"verified": dense_valid, "observation": observation}
                    row["passed"] = row["passed"] and dense_valid
                    row["criterion"] += "; frozen endpoint-only integration and native cubic dense policy, zero output-clipped steps"
            elif expectation == "unsupported":
                row["passed"] = process.returncode == 0 and native.get("status") == "unsupported"
                row["criterion"] = "time-dependent implicit operator receives typed unsupported disposition"
            else:
                row["passed"] = process.returncode == 0 and native.get("status") == "typed_rejection" and native.get("reported_success") is False and native["true_residual"] > native["tolerance"]
                row["criterion"] = "singular shifted W returns failure with independently retained nonzero true residual"
        except (ValueError, KeyError, TypeError) as exc:
            row["passed"] = False
            row["error"] = str(exc)
        rows.append(row)
        dump(args.output / "CHECKPOINT.json", rows)
    result = {"schema": "RDI-local-handoff-smoke-v1", "started_utc": started, "finished_utc": datetime.now(timezone.utc).isoformat(), "source_commit": args.source_commit, "source_tree": git("rev-parse", "HEAD^{tree}").decode().strip(), "native_binary": str(args.binary.resolve()), "native_binary_sha256": observed, "core": args.core, "passed": sum(bool(r["passed"]) for r in rows), "total": len(rows), "status": "PASS_FOCUSED_HANDOFF_SMOKE" if all(r["passed"] for r in rows) else "FAILED_FOCUSED_HANDOFF_SMOKE", "scope": "reproducibility, one smooth accuracy witness and typed unsupported/singular behavior; no performance or full qualification claim", "rows": rows}
    dump(args.output / "RESULT.json", result)
    print(json.dumps({k: result[k] for k in ["status", "passed", "total", "source_commit", "native_binary_sha256"]}, indent=2))
    return 0 if all(r["passed"] for r in rows) else 1


if __name__ == "__main__":
    raise SystemExit(main())
