#!/usr/bin/env python3
"""Bounded functional smoke checks for repaired Python/Julia measurement adapters.

Runs only four named case/arm/tolerance combinations, never the full campaign.
Requires pre-existing environments; does not install or rebuild dependencies.
Every phase deadline is watched by a separate process; overall limit is 15 min.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import signal
import struct
import subprocess
import time

def inspect_rows(path):
    results = []
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    assert len(rows) == 1, f"Expected one selected arm/tolerance row, got {len(rows)}"
    for r in rows:
        assert r["measurement_schema"] == "RDI-external-measurement-v2"
        assert r["cold_wall_seconds"] is None
        assert r["timing_scope"] == "solver_setup_integration_requested_output"
        assert r["status"] == "success", (r["status"], r.get("message"))
        ts, ys = r["requested_times"], r["requested_states"]
        assert len(ts) == len(ys) == 12
        assert all(len(y) == r["n"] for y in ys)
        assert all(math.isfinite(v) for y in ys for v in y)
        raw = b"".join(struct.pack("<d", v) for y in ys for v in y)
        assert hashlib.sha256(raw).hexdigest() == r["trajectory_sha256"]
        assert r["timed_repeats_validated"] is True
        assert len(r["repeat_validation"]) == 2
        assert all(v["status"] == "success" and v["complete"] and v["clock_matches_requested"]
                   for v in r["repeat_validation"])
        assert all(v["initial_state_valid"] for v in r["repeat_validation"])
        assert r["error_aggregation"] == "max_over_primary_and_validated_timed_repeats"
        for key in ("dense_error", "interior_dense_error", "endpoint_error"):
            assert r[key] == max(v[key] for v in r["repeat_validation"])
        hashes = {r["trajectory_sha256"]}
        for variant in r["trajectory_variants"]:
            raw_variant = b"".join(struct.pack("<d", v) for y in variant["requested_states"] for v in y)
            assert hashlib.sha256(raw_variant).hexdigest() == variant["trajectory_sha256"]
            hashes.add(variant["trajectory_sha256"])
        assert all(v["trajectory_sha256"] in hashes for v in r["repeat_validation"])
        assert all(0 < x <= 8 for x in r["timed_samples"])
        assert r["work"]["linear_iters"] is None
        results.append({k: r.get(k) for k in (
            "case", "arm", "status", "dense_error", "first_solve_wall_seconds",
            "warmup_wall_seconds", "warm_wall_seconds", "trajectory_sha256",
            "alloc_bytes", "peak_traced_bytes", "linear_backend_diagnostic")})
    return results

def kill_group(proc):
    if proc.poll() is not None:
        return
    os.killpg(proc.pid, signal.SIGTERM)
    try:
        proc.wait(timeout=1)
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, signal.SIGKILL)
        proc.wait(timeout=2)

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo-root", type=Path, default=Path(__file__).resolve().parents[4])
    ap.add_argument("--runtime-root", type=Path, required=True)
    ap.add_argument("--julia-bin", type=Path, required=True)
    ap.add_argument("--out-dir", type=Path, required=True)
    ap.add_argument("--only", action="append", choices=["scipy_h01", "diffrax_fft_h07", "julia_tsit5_h01", "julia_fft_h07"])
    args = ap.parse_args()
    args.out_dir.mkdir(parents=True, exist_ok=True)
    report_path = args.out_dir / "B_VALIDATION.json"
    if report_path.exists():
        raise SystemExit(f"Refusing to overwrite {report_path}")
    harness = args.repo_root / "research/vigilode_rdi/external_adversarial_20261204/harnesses"
    py = args.runtime_root / "py_venv/bin/python"
    julia = [str(args.julia_bin), "--startup-file=no", f"--project={args.runtime_root / 'julia_proj'}"]
    env = dict(os.environ)
    env.update({k: "1" for k in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS",
                                 "NUMEXPR_NUM_THREADS", "JULIA_NUM_THREADS", "RAYON_NUM_THREADS")})
    env["XLA_FLAGS"] = "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1"
    specs = [
        ("scipy_h01", [str(py), "-B", str(harness / "rdi_python_bench.py")],
         "H01", "scipy_dop853", ["--alloc-audit"]),
        ("diffrax_fft_h07", [str(py), "-B", str(harness / "rdi_python_bench.py")],
         "H07", "diffrax_kencarp4_fft_jit", []),
        ("julia_tsit5_h01", julia + [str(harness / "rdi_julia_sciml_bench.jl")],
         "H01", "julia_tsit5", []),
        ("julia_fft_h07", julia + [str(harness / "rdi_julia_sciml_bench.jl")],
         "H07", "julia_kencarp47_fft", []),
    ]
    if args.only:
        specs = [entry for entry in specs if entry[0] in args.only]
    started = time.monotonic()
    report = {"schema": "RDI-repair-python-julia-smoke-v1", "tests": [],
              "overall_cap_seconds": 900, "per_solve_cap_seconds": 8,
              "warmup_cap_seconds": 60, "timing_authority": "functional_smoke_only",
              "source_sha256": {name: hashlib.sha256((harness / name).read_bytes()).hexdigest()
                                for name in ["rdi_python_bench.py", "rdi_julia_sciml_bench.jl"]}}
    for name, executable, case, arm, extra in specs:
        out = args.out_dir / (name + ".jsonl")
        state = args.out_dir / (name + ".watchdog.json")
        if out.exists():
            raise SystemExit(f"Refusing to overwrite {out}")
        cmd = ["taskset", "-c", "0"] + executable + [
            "--repo-root", str(args.repo_root), "--out", str(out),
            "--case", case, "--arm", arm, "--rtol", "1e-6", "--repeats", "1",
            "--wall-cap", "8", "--warmup-cap", "60", "--watchdog-state", str(state)] + extra
        test = {"name": name, "command": cmd, "out": str(out)}
        t0 = time.monotonic()
        with (args.out_dir / (name + ".stdout.log")).open("w") as stdout, \
             (args.out_dir / (name + ".stderr.log")).open("w") as stderr:
            proc = subprocess.Popen(cmd, stdout=stdout, stderr=stderr, env=env, start_new_session=True)
            reason = None
            while proc.poll() is None:
                if time.monotonic() - started > 900 or time.monotonic() - t0 > 180:
                    reason = "overall_or_process_watchdog"
                try:
                    phase = json.loads(state.read_text())
                    if phase.get("phase") != "idle" and time.time() > phase["deadline_epoch"] + 0.10:
                        reason = "external_phase_watchdog:" + phase["phase"]
                except (FileNotFoundError, json.JSONDecodeError, KeyError):
                    pass
                if reason:
                    kill_group(proc)
                    break
                time.sleep(0.02)
            test["exit_code"] = proc.wait()
            test["elapsed_seconds"] = time.monotonic() - t0
            test["watchdog_reason"] = reason
        try:
            assert test["exit_code"] == 0 and reason is None
            test["rows"] = inspect_rows(out)
            test["pass"] = True
        except Exception as exc:
            test["pass"] = False
            test["failure"] = repr(exc)
        report["tests"].append(test)
        print(json.dumps({"test": name, "pass": test["pass"], "elapsed_seconds": test["elapsed_seconds"]}), flush=True)
        report_path.write_text(json.dumps(report, indent=2) + "\n")
    report["all_pass"] = all(x["pass"] for x in report["tests"])
    report["elapsed_seconds"] = time.monotonic() - started
    report_path.write_text(json.dumps(report, indent=2) + "\n")
    return 0 if report["all_pass"] else 1

if __name__ == "__main__":
    raise SystemExit(main())
