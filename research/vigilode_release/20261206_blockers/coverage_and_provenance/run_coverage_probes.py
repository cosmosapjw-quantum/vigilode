#!/usr/bin/env python3
"""Run bounded Lane B runtime decomposition probes for:
1) spatial_adjoint_contracts (standalone measurement + dev, plus 6 per-grid subprocesses)
2) ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved (36 per-(n,arm) subprocesses)

Strictly preserves unmodified solver semantics and legacy test files, logs all
stdout/stderr (losslessly gzipping any log > 10 MiB with uncompressed SHA-256),
and separates empirical runtime locus from static guard absence.
"""
from __future__ import annotations

import gzip
import hashlib
import json
import os
import pathlib
import signal
import subprocess
import sys
import time
from typing import Any

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206")
PRESERVED_TARGET = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-release-blockers/target"
)
COV_DIR = WT / "research/vigilode_release/20261206_blockers/coverage_and_provenance"
LOG_DIR = COV_DIR / "logs"
RAW_DIR = COV_DIR / "raw"
MAX_RAW_BYTES = 10 * 1024 * 1024


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_bounded_proc(
    label: str,
    argv: list[str],
    budget_s: float,
    extra_env: dict[str, str] | None = None,
    out_dir: pathlib.Path = LOG_DIR,
) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.update(
        {
            "CARGO_TARGET_DIR": str(PRESERVED_TARGET),
            "CARGO_BUILD_JOBS": "2",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "CARGO_NET_OFFLINE": "true",
        }
    )
    if extra_env:
        env.update(extra_env)

    stdout_path = out_dir / f"{label}.stdout.log"
    stderr_path = out_dir / f"{label}.stderr.log"

    t0 = time.monotonic()
    timed_out = False
    with stdout_path.open("wb") as fout, stderr_path.open("wb") as ferr:
        proc = subprocess.Popen(
            argv,
            cwd=str(WT),
            env=env,
            stdout=fout,
            stderr=ferr,
            start_new_session=True,
        )
        try:
            exit_code = proc.wait(timeout=budget_s)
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

    def finalize_log(p: pathlib.Path) -> dict[str, Any]:
        raw = p.read_bytes()
        raw_sha = sha256_bytes(raw)
        raw_len = len(raw)
        if raw_len > MAX_RAW_BYTES:
            gz_path = p.with_suffix(p.suffix + ".gz")
            with gzip.open(gz_path, "wb", compresslevel=6) as gz:
                gz.write(raw)
            p.unlink()
            return {
                "path": str(gz_path.relative_to(WT)),
                "compressed": True,
                "uncompressed_bytes": raw_len,
                "uncompressed_sha256": raw_sha,
                "compressed_bytes": gz_path.stat().st_size,
            }
        return {
            "path": str(p.relative_to(WT)),
            "compressed": False,
            "uncompressed_bytes": raw_len,
            "uncompressed_sha256": raw_sha,
        }

    receipt = {
        "label": label,
        "argv": argv,
        "budget_seconds": budget_s,
        "exit_code": exit_code,
        "timed_out": timed_out,
        "wall_seconds": round(wall, 6),
        "rayon_num_threads_env": env["RAYON_NUM_THREADS"],
        "stdout": finalize_log(stdout_path),
        "stderr": finalize_log(stderr_path),
    }
    (out_dir / f"{label}.receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    return receipt


def find_spatial_test_bin(profile_dir: str) -> pathlib.Path:
    deps_dir = PRESERVED_TARGET / profile_dir / "deps"
    cands = sorted(
        [
            p
            for p in deps_dir.glob("spatial_adjoint_contracts-*")
            if p.is_file() and os.access(p, os.X_OK) and not p.name.endswith(".d")
        ],
        key=lambda p: p.stat().st_mtime,
        reverse=True,
    )
    if not cands:
        raise FileNotFoundError(f"no spatial_adjoint_contracts binary in {deps_dir}")
    return cands[0]


def parse_progress_lines(stderr_path: pathlib.Path) -> list[dict[str, Any]]:
    out = []
    if not stderr_path.exists():
        return out
    for line in stderr_path.read_text(errors="replace").splitlines():
        if line.startswith("PROGRESS "):
            try:
                out.append(json.loads(line[len("PROGRESS ") :]))
            except Exception:
                pass
    return out


def main() -> int:
    RAW_DIR.mkdir(parents=True, exist_ok=True)
    spatial_probe_bin = PRESERVED_TARGET / "measurement/examples/frg_spatial_portfolio_probe"
    c5_probe_bin = PRESERVED_TARGET / "measurement/examples/frg_c5_crossover_arm_probe"
    if not spatial_probe_bin.exists() or not c5_probe_bin.exists():
        print("ERROR: measurement probe binaries missing; build them first!", file=sys.stderr)
        return 2

    # --- PART 1A: Standalone spatial_adjoint_contracts::source_owned_primal_replay_portfolio ---
    meas_test_bin = find_spatial_test_bin("measurement")
    dev_test_bin = find_spatial_test_bin("debug")

    r_meas_standalone = run_bounded_proc(
        "SPATIAL_PORTFOLIO_STANDALONE_MEASUREMENT",
        [
            str(meas_test_bin),
            "--exact",
            "source_owned_primal_replay_portfolio",
            "--test-threads=1",
            "--nocapture",
        ],
        budget_s=120.0,
    )
    print("SPATIAL_PORTFOLIO_STANDALONE_MEASUREMENT:", r_meas_standalone["exit_code"], r_meas_standalone["wall_seconds"], "timeout=", r_meas_standalone["timed_out"])

    r_dev_standalone = run_bounded_proc(
        "SPATIAL_PORTFOLIO_STANDALONE_DEV",
        [
            str(dev_test_bin),
            "--exact",
            "source_owned_primal_replay_portfolio",
            "--test-threads=1",
            "--nocapture",
        ],
        budget_s=180.0,
    )
    print("SPATIAL_PORTFOLIO_STANDALONE_DEV:", r_dev_standalone["exit_code"], r_dev_standalone["wall_seconds"], "timeout=", r_dev_standalone["timed_out"])

    # --- PART 1B: Measure dev-profile individual runtime of ALL 58 tests in spatial_adjoint_contracts (20s cap each, concise --quiet) ---
    # Wait: run fast timing survey on the portfolio tests in dev profile (up to 45s cap for heavy ones) to localize the 300s full-suite timeout!
    test_list_lines = (LOG_DIR / "SPATIAL_TEST_LIST.stdout.log").read_text().splitlines()
    all_spatial_tests = [
        line.split(":")[0].strip() for line in test_list_lines if line.endswith(": test")
    ]
    # Run each test in dev profile with 30s cap (no --nocapture so stdout stays tiny!) to build complete per-test runtime table
    dev_per_test: list[dict[str, Any]] = []
    dev_survey_dir = LOG_DIR / "spatial_dev_survey"
    dev_survey_dir.mkdir(parents=True, exist_ok=True)
    for tname in all_spatial_tests:
        cap = 45.0 if "portfolio" in tname else 15.0
        t0 = time.monotonic()
        timed_out = False
        proc = subprocess.Popen(
            [str(dev_test_bin), "--exact", tname, "--test-threads=1"],
            cwd=str(WT),
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            start_new_session=True,
            env={
                **os.environ,
                "RUST_TEST_THREADS": "1",
                "RAYON_NUM_THREADS": "1",
                "OMP_NUM_THREADS": "1",
                "OPENBLAS_NUM_THREADS": "1",
                "MKL_NUM_THREADS": "1",
            },
        )
        try:
            out_b, err_b = proc.communicate(timeout=cap)
            rc = proc.returncode
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                out_b, err_b = proc.communicate(timeout=3)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                out_b, err_b = proc.communicate()
            rc = proc.returncode
        wall = time.monotonic() - t0
        dev_per_test.append(
            {
                "test": tname,
                "exit_code": rc,
                "timed_out": timed_out,
                "cap_seconds": cap,
                "wall_seconds": round(wall, 6),
                "captured_stdout_bytes": len(out_b),
            }
        )
    dev_per_test_sorted = sorted(dev_per_test, key=lambda r: r["wall_seconds"], reverse=True)
    print(
        f"SPATIAL_DEV_58_SURVEY: total_sum={sum(r['wall_seconds'] for r in dev_per_test):.2f}s, "
        f"timeouts={sum(1 for r in dev_per_test if r['timed_out'])}, "
        f"top3={[(r['test'], r['wall_seconds']) for r in dev_per_test_sorted[:3]]}"
    )

    # --- PART 1C: Bounded per-grid subprocesses via frg_spatial_portfolio_probe (measurement profile, 60s cap each) ---
    grids = [
        "box2_small",
        "box3_small",
        "sphere_odd",
        "sphere128",
        "sphere512",
        "holdout_sphere153",
    ]
    spatial_grid_results = []
    for g in grids:
        out_json = RAW_DIR / f"spatial_probe_{g}.json"
        rec = run_bounded_proc(
            f"SPATIAL_PROBE_GRID_{g}",
            [str(spatial_probe_bin), "--grid", g, "--out", str(out_json)],
            budget_s=60.0,
        )
        parsed = json.loads(out_json.read_text()) if out_json.exists() else None
        grid_entry = parsed["grids"][0] if parsed and parsed.get("grids") else None
        spatial_grid_results.append(
            {
                "grid": g,
                "receipt": rec,
                "total_wall_seconds": parsed["total_wall_seconds"] if parsed else None,
                "n": grid_entry["n"] if grid_entry else None,
                "setup_wall_seconds": grid_entry["setup_wall_seconds"] if grid_entry else None,
                "cell_count": grid_entry["cell_count"] if grid_entry else 0,
                "slowest_cells": sorted(
                    grid_entry["cells"], key=lambda c: c["wall_seconds"], reverse=True
                )[:5]
                if grid_entry
                else [],
            }
        )
        print(f"SPATIAL_PROBE_GRID_{g}: rc={rec['exit_code']} wall={rec['wall_seconds']}s timeout={rec['timed_out']}")

    # --- PART 2: 36 bounded single-arm subprocesses for c5_measured_crossover_paired_interleaved (15s cap each) ---
    ns = [25, 50, 100, 200, 400, 800]
    arms = [
        ("dense", "1"),
        ("mf_independent_seq", "1"),
        ("mf_independent_par6", "6"),
        ("mf_independent_r10_seq", "1"),
        ("mf_independent_r10_par6", "6"),
        ("mf_block", "1"),
    ]
    c5_results: list[dict[str, Any]] = []
    c5_log_dir = LOG_DIR / "c5_arms"
    c5_log_dir.mkdir(parents=True, exist_ok=True)
    for n in ns:
        for arm, rayon_threads in arms:
            label = f"C5_n{n}_{arm}"
            out_json = RAW_DIR / f"{label}.json"
            rec = run_bounded_proc(
                label,
                [
                    str(c5_probe_bin),
                    "--n",
                    str(n),
                    "--arm",
                    arm,
                    "--reps",
                    "1",
                    "--progress-interval-ms",
                    "500",
                    "--out",
                    str(out_json),
                ],
                budget_s=15.0,
                extra_env={"RAYON_NUM_THREADS": rayon_threads},
                out_dir=c5_log_dir,
            )
            parsed = json.loads(out_json.read_text()) if out_json.exists() else None
            stderr_file = WT / rec["stderr"]["path"]
            progress = parse_progress_lines(stderr_file) if not rec["stderr"]["compressed"] else []
            last_prog = progress[-1] if progress else None
            rec0 = parsed["records"][0] if parsed and parsed.get("records") else None
            row = {
                "n": n,
                "arm": arm,
                "rayon_num_threads_env": rayon_threads,
                "exit_code": rec["exit_code"],
                "timed_out": rec["timed_out"],
                "wall_seconds": rec["wall_seconds"],
                "status": rec0["status"] if rec0 else ("TIMEOUT_15S" if rec["timed_out"] else "NONZERO_EXIT"),
                "reached_t_end": rec0["reached_t_end"] if rec0 else False,
                "t_reached": rec0["t_reached"] if rec0 else (last_prog.get("t", last_prog.get("t_after_start")) if last_prog else None),
                "h0": rec0["h0"] if rec0 else (progress[0].get("h0") if progress else None),
                "jacobian_norm_bound": rec0["jacobian_norm_bound"] if rec0 else (progress[0].get("bound") if progress else None),
                "attempts": rec0["attempts"] if rec0 else (last_prog.get("attempts") if last_prog else None),
                "accepted_decisions": rec0["accepted_decisions"] if rec0 else (last_prog.get("accepted_decisions") if last_prog else None),
                "rejected_decisions": rec0["rejected_decisions"] if rec0 else (last_prog.get("rejected_decisions") if last_prog else None),
                "min_hh": rec0["min_hh"] if rec0 else (last_prog.get("min_hh") if last_prog else None),
                "max_hh": rec0["max_hh"] if rec0 else (last_prog.get("max_hh") if last_prog else None),
                "last_hh": rec0["last_hh"] if rec0 else (last_prog.get("last_hh") if last_prog else None),
                "stagnation_t_plus_hh_eq_t": rec0["stagnation_t_plus_hh_eq_t"] if rec0 else (last_prog.get("stagnation_t_plus_hh_eq_t") if last_prog else None),
                "setup_seconds": rec0["setup_seconds"] if rec0 else (progress[0].get("setup_seconds") if progress else None),
                "starter_seconds": rec0["starter_seconds"] if rec0 else (progress[0].get("starter_seconds") if progress else None),
                "steps_work": rec0["steps"] if rec0 else (
                    {
                        "linear_solves": last_prog.get("linear_solves"),
                        "linear_iterations": last_prog.get("linear_iterations"),
                        "jvp_calls": last_prog.get("jvp_calls"),
                        "lu": last_prog.get("lu"),
                    }
                    if last_prog
                    else None
                ),
                "progress_count": len(progress),
                "last_progress": last_prog,
            }
            c5_results.append(row)
            print(
                f"{label}: rc={row['exit_code']} timeout={row['timed_out']} wall={row['wall_seconds']:.3f}s "
                f"t={row['t_reached']} att={row['attempts']} acc={row['accepted_decisions']} rej={row['rejected_decisions']} "
                f"stagn={row['stagnation_t_plus_hh_eq_t']}"
            )

    out_summary = {
        "schema": "vigilode.coverage-decomposition-result.v1",
        "unit": "VIGILODE-REL-BLOCKERS-20261206",
        "date_kst": "2026-12-06",
        "full_suite_coverage_claimed_pass": False,
        "legacy_test_files_modified": False,
        "unmodified_solver_semantics": True,
        "static_guard_absence_vs_empirical_locus_separated": True,
        "spatial_adjoint_contracts": {
            "total_test_count": len(all_spatial_tests),
            "standalone_portfolio_measurement": r_meas_standalone,
            "standalone_portfolio_dev": r_dev_standalone,
            "dev_58_test_survey_total_wall_seconds": round(
                sum(r["wall_seconds"] for r in dev_per_test), 6
            ),
            "dev_58_test_survey_timeouts": sum(1 for r in dev_per_test if r["timed_out"]),
            "dev_58_test_survey_top15_slowest": dev_per_test_sorted[:15],
            "dev_58_test_survey_all": dev_per_test,
            "per_grid_measurement_probes": spatial_grid_results,
        },
        "c5_measured_crossover_paired_interleaved": {
            "total_cells": len(c5_results),
            "completed_ok_cells": sum(1 for r in c5_results if r["status"] == "ok"),
            "timed_out_15s_cells": sum(1 for r in c5_results if r["timed_out"]),
            "error_stopped_cells": sum(
                1 for r in c5_results if not r["timed_out"] and r["status"] != "ok"
            ),
            "any_stagnation_t_plus_hh_eq_t_observed": any(
                (r["stagnation_t_plus_hh_eq_t"] or 0) > 0 for r in c5_results
            ),
            "note_on_9_rep_full_c5_projection": (
                "Full c5_measured_crossover_paired_interleaved runs 9 reps (2 warmup + 7 timed) across "
                "all 6 arms for n in [25, 50, 100, 200, 400, 800] sequentially; multiply 1-rep wall time by 9 "
                "for completed arms (and note lower bound > 9 * 15s = 135s per timed-out cell)."
            ),
            "cells": c5_results,
        },
    }
    (COV_DIR / "COVERAGE_DECOMPOSITION_RESULT.json").write_text(
        json.dumps(out_summary, indent=2) + "\n"
    )
    print("WROTE COVERAGE_DECOMPOSITION_RESULT.json")
    return 0


if __name__ == "__main__":
    sys.exit(main())
