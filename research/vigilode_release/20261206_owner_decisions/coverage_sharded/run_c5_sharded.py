#!/usr/bin/env python3
"""Profiled, budget-bounded sharded orchestrator for `c5_profiled_sharded_runner`.

Executes `c5_measured_crossover_paired_interleaved` dimensions `n in [25, 50, 100, 200, 400, 800]`
sequentially under the `measurement` profile according to `C5_BUDGET_AND_PROTOCOL_SPEC.json`:
- `n in {25, 50, 100, 200}`: 60s/integration, 45m/dimension, rotated (2 warmup + 7 retained)
- `n = 400`: 180s/integration, 90m/dimension, 1-rep preflight (time subtracted from 90m) + rotated (2 + 7)
- `n = 800`: 600s/integration, 3h/dimension, 1-rep preflight (time subtracted from 3h) + rotated (2 + 7)

Strictly enforces OS process-group watchdogs (`remaining_dim_budget + 30s`), captures `/proc/loadavg`
and top CPU processes before/after each dimension, never overwrites prior raw evidence, and strictly
separates `outer_exit_zero` from `solver_complete_ok` and `dimension_protocol_status`.

Exit code semantics:
- 0: Bounded sharded measurement harness executed all scheduled invocations without subprocess crash
  or OS watchdog kill and wrote `--out`. NEVER implies `solver_complete_ok` or `PASS`!
- 1: At least one subprocess crashed or hit the OS watchdog (receipt still written with `INCOMPLETE`).
- 2: CLI / missing binary / spec validation error.
"""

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
from typing import Any

DEFAULT_RAW_DIR = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/raw/c5"
)
DEFAULT_SPEC = pathlib.Path(__file__).resolve().parent / "C5_BUDGET_AND_PROTOCOL_SPEC.json"
GZIP_THRESHOLD_BYTES = 5 * 1024 * 1024
SIGTERM_GRACE_SECONDS = 5.0
FORBIDDEN_WRITE_SUBSTRINGS = (
    "20261205_full_gate",
    "20261206_blockers",
    "20261205-full-gate",
    "20261206-release-blockers",
)


def utc_now_iso() -> str:
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: pathlib.Path) -> tuple[int, str]:
    h = hashlib.sha256()
    total = 0
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            total += len(chunk)
            h.update(chunk)
    return total, h.hexdigest()


def assert_safe_output_path(path: pathlib.Path, label: str) -> None:
    resolved = str(path.resolve())
    for forbidden in FORBIDDEN_WRITE_SUBSTRINGS:
        if forbidden in resolved:
            raise ValueError(
                f"Refusing to write {label} inside protected prior evidence path: {resolved}"
            )


def capture_host_snapshot() -> dict[str, Any]:
    snap: dict[str, Any] = {"recorded_utc": utc_now_iso()}
    try:
        raw_load = pathlib.Path("/proc/loadavg").read_text(encoding="utf-8").strip()
        parts = raw_load.split()
        snap["loadavg_raw"] = raw_load
        if len(parts) >= 4:
            snap["load_1m"] = float(parts[0])
            snap["load_5m"] = float(parts[1])
            snap["load_15m"] = float(parts[2])
            snap["runnable_entities"] = parts[3]
    except Exception as exc:  # noqa: BLE001
        snap["loadavg_error"] = str(exc)

    try:
        proc = subprocess.run(
            ["ps", "-eo", "pid,ppid,stat,pcpu,pmem,etime,comm", "--sort=-pcpu"],
            capture_output=True,
            text=True,
            timeout=10.0,
            check=False,
        )
        lines = [line.rstrip() for line in proc.stdout.splitlines() if line.strip()]
        snap["top_cpu_processes"] = lines[:15]
    except Exception as exc:  # noqa: BLE001
        snap["top_cpu_processes_error"] = str(exc)
    return snap


def controlled_env() -> dict[str, str]:
    env = os.environ.copy()
    # Keep default global pools at 1; `par6` arms construct an explicit local 6-thread
    # Rayon pool via `ParallelExecution::rayon(6)` inside the Rust runner.
    env.update(
        {
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "CARGO_NET_OFFLINE": "true",
        }
    )
    return env


def finalize_log_file(path: pathlib.Path) -> dict[str, Any]:
    raw = path.read_bytes()
    raw_len = len(raw)
    raw_sha = sha256_bytes(raw)
    if raw_len > GZIP_THRESHOLD_BYTES:
        gz_path = path.with_suffix(path.suffix + ".gz")
        with gzip.open(gz_path, "wb", compresslevel=6) as gz:
            gz.write(raw)
        path.unlink()
        return {
            "path": str(gz_path),
            "compressed": True,
            "uncompressed_bytes": raw_len,
            "uncompressed_sha256": raw_sha,
            "compressed_bytes": gz_path.stat().st_size,
        }
    return {
        "path": str(path),
        "compressed": False,
        "uncompressed_bytes": raw_len,
        "uncompressed_sha256": raw_sha,
    }


def run_process_group(
    argv: list[str],
    watchdog_timeout_sec: float,
    stdout_path: pathlib.Path,
    stderr_path: pathlib.Path,
    env: dict[str, str],
) -> tuple[int, bool, float, bool]:
    t0 = time.monotonic()
    timed_out = False
    sigkill_used = False
    with stdout_path.open("wb") as fout, stderr_path.open("wb") as ferr:
        proc = subprocess.Popen(
            argv,
            stdout=fout,
            stderr=ferr,
            env=env,
            start_new_session=True,
        )
        try:
            exit_code = proc.wait(timeout=watchdog_timeout_sec)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                exit_code = proc.wait(timeout=SIGTERM_GRACE_SECONDS)
            except subprocess.TimeoutExpired:
                sigkill_used = True
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                exit_code = proc.wait()
    wall = time.monotonic() - t0
    return exit_code, timed_out, wall, sigkill_used


def run_phase(
    *,
    binary: pathlib.Path,
    n: int,
    mode: str,
    integration_cap_sec: float,
    dimension_cap_sec: float,
    warmups: int,
    retained: int,
    out_json: pathlib.Path,
    log_dir: pathlib.Path,
    watchdog_grace_sec: float,
    env: dict[str, str],
) -> tuple[dict[str, Any], dict[str, Any] | None]:
    if out_json.exists():
        out_json.unlink()

    argv = [
        str(binary),
        "--n",
        str(n),
        "--mode",
        mode,
        "--integration-cap-sec",
        f"{integration_cap_sec:.6f}",
        "--dimension-cap-sec",
        f"{dimension_cap_sec:.6f}",
        "--warmups",
        str(warmups),
        "--retained",
        str(retained),
        "--out",
        str(out_json),
    ]
    stdout_path = log_dir / f"c5_n{n}_{mode}.stdout.log"
    stderr_path = log_dir / f"c5_n{n}_{mode}.stderr.log"
    watchdog_timeout = max(1.0, dimension_cap_sec) + watchdog_grace_sec

    started_utc = utc_now_iso()
    exit_code, watchdog_timed_out, wall, sigkill_used = run_process_group(
        argv,
        watchdog_timeout,
        stdout_path,
        stderr_path,
        env,
    )
    finished_utc = utc_now_iso()
    stdout_meta = finalize_log_file(stdout_path)
    stderr_meta = finalize_log_file(stderr_path)

    parsed: dict[str, Any] | None = None
    raw_meta: dict[str, Any] | None = None
    parse_error: str | None = None
    if out_json.is_file():
        raw_bytes, raw_sha = sha256_file(out_json)
        raw_meta = {
            "path": str(out_json),
            "bytes": raw_bytes,
            "sha256": raw_sha,
        }
        try:
            parsed = json.loads(out_json.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            parse_error = str(exc)

    outer_exit_zero = (exit_code == 0) and (not watchdog_timed_out) and (parsed is not None)
    phase_receipt = {
        "mode": mode,
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "argv": argv,
        "integration_cap_sec": integration_cap_sec,
        "dimension_cap_sec_passed": round(dimension_cap_sec, 6),
        "watchdog_timeout_sec": round(watchdog_timeout, 6),
        "warmups": warmups,
        "retained": retained,
        "outer_exit_code": exit_code,
        "outer_exit_zero": outer_exit_zero,
        "watchdog_timed_out": watchdog_timed_out,
        "sigkill_used": sigkill_used,
        "wall_seconds": round(wall, 6),
        "invocation_status": parsed["invocation_status"] if parsed else "INCOMPLETE",
        "protocol_budget_exhausted": (
            bool(parsed.get("protocol_budget_exhausted", True)) if parsed else True
        ),
        "all_arms_all_retained_complete_ok": (
            bool(parsed.get("all_arms_all_retained_complete_ok", False)) if parsed else False
        ),
        "winner_arm_among_comparable_complete_only": (
            parsed.get("winner_arm_among_comparable_complete_only") if parsed else None
        ),
        "raw_json": raw_meta,
        "parse_error": parse_error,
        "stdout": stdout_meta,
        "stderr": stderr_meta,
    }
    return phase_receipt, parsed


def fmt_opt_float(val: Any, fmt: str = ".4f") -> str:
    if val is None:
        return "null"
    return format(float(val), fmt)


def print_summary_table(rows: list[dict[str, Any]]) -> None:
    header = (
        f"{'n':>4} | {'arm':<24} | {'dim_status':<36} | {'ok/ret':>6} | "
        f"{'med_ok(s)':>10} | {'diag_med(s)':>11} | {'spd_vs_d':>9} | {'wrms_tol':>9}"
    )
    print("\n" + header)
    print("-" * len(header))
    for r in rows:
        ok_str = f"{r['retained_complete_ok_count']}/{r['retained_target']}"
        print(
            f"{r['n']:>4} | {r['arm']:<24} | {r['dimension_protocol_status']:<36} | {ok_str:>6} | "
            f"{fmt_opt_float(r['median_seconds_complete_only']):>10} | "
            f"{fmt_opt_float(r['raw_median_seconds_all_finished_diagnostic']):>11} | "
            f"{fmt_opt_float(r['valid_speedup_vs_dense'], '.3f'):>9} | "
            f"{fmt_opt_float(r['endpoint_wrms_diff_vs_dense_in_tol_units'], '.2e'):>9}"
        )


def write_json(path: pathlib.Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        required=True,
        type=pathlib.Path,
        help="Path to compiled measurement-profile c5_profiled_sharded_runner binary.",
    )
    parser.add_argument(
        "--out",
        required=True,
        type=pathlib.Path,
        help="Output summary JSON path (e.g. C5_SHARDED_RESULT.json).",
    )
    parser.add_argument(
        "--raw-dir",
        type=pathlib.Path,
        default=DEFAULT_RAW_DIR,
        help="Directory for per-dimension raw JSON outputs and subprocess logs.",
    )
    parser.add_argument(
        "--spec",
        type=pathlib.Path,
        default=DEFAULT_SPEC,
        help="Path to C5_BUDGET_AND_PROTOCOL_SPEC.json.",
    )
    parser.add_argument(
        "--dimensions",
        type=str,
        default=None,
        help="Optional comma-separated subset of dimensions from spec (defaults to all 6).",
    )
    args = parser.parse_args()

    binary = args.binary.resolve()
    out_path = args.out.resolve()
    raw_dir = args.raw_dir.resolve()
    spec_path = args.spec.resolve()

    assert_safe_output_path(out_path, "--out")
    assert_safe_output_path(raw_dir, "--raw-dir")

    if not binary.is_file() or not os.access(binary, os.X_OK):
        print(f"ERROR: binary missing or not executable: {binary}", file=sys.stderr)
        return 2
    if not spec_path.is_file():
        print(f"ERROR: spec missing: {spec_path}", file=sys.stderr)
        return 2

    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    spec_dims: list[dict[str, Any]] = spec["dimensions"]
    spec_arms: list[dict[str, Any]] = spec["arms"]
    watchdog_grace_sec = float(spec["process_guard"]["watchdog_grace_over_remaining_budget_seconds"])

    if args.dimensions is not None:
        try:
            wanted = {int(tok.strip()) for tok in args.dimensions.split(",") if tok.strip()}
        except ValueError as exc:
            print(f"ERROR: bad --dimensions: {exc}", file=sys.stderr)
            return 2
        selected_dims = [d for d in spec_dims if int(d["n"]) in wanted]
        if len(selected_dims) != len(wanted) or not selected_dims:
            print(
                f"ERROR: --dimensions {sorted(wanted)} not all present in spec "
                f"{[int(d['n']) for d in spec_dims]}",
                file=sys.stderr,
            )
            return 2
    else:
        selected_dims = spec_dims

    raw_dir.mkdir(parents=True, exist_ok=True)
    log_dir = raw_dir / "logs"
    log_dir.mkdir(parents=True, exist_ok=True)

    bin_bytes, bin_sha = sha256_file(binary)
    spec_bytes, spec_sha = sha256_file(spec_path)
    env = controlled_env()

    campaign_started_utc = utc_now_iso()
    campaign_t0 = time.monotonic()

    dimension_records: list[dict[str, Any]] = []
    summary_table: list[dict[str, Any]] = []

    for dim in selected_dims:
        n = int(dim["n"])
        integration_cap = float(dim["integration_cap_sec"])
        dim_budget = float(dim["dimension_cap_sec"])
        do_preflight = bool(dim["preflight"])
        warmups = int(dim["warmups"])
        retained = int(dim["retained"])

        host_before = capture_host_snapshot()
        dim_started_utc = utc_now_iso()
        dim_t0 = time.monotonic()

        preflight_receipt: dict[str, Any] | None = None
        preflight_parsed: dict[str, Any] | None = None
        preflight_elapsed = 0.0

        if do_preflight:
            remaining_pre = max(0.0, dim_budget - (time.monotonic() - dim_t0))
            print(
                f"[c5 n={n}] starting preflight (integration_cap={integration_cap}s, "
                f"dim_budget={remaining_pre:.1f}s)",
                flush=True,
            )
            preflight_receipt, preflight_parsed = run_phase(
                binary=binary,
                n=n,
                mode="preflight",
                integration_cap_sec=integration_cap,
                dimension_cap_sec=remaining_pre,
                warmups=int(dim["preflight_warmups"]),
                retained=int(dim["preflight_retained"]),
                out_json=raw_dir / f"c5_n{n}_preflight.json",
                log_dir=log_dir,
                watchdog_grace_sec=watchdog_grace_sec,
                env=env,
            )
            preflight_elapsed = time.monotonic() - dim_t0
            print(
                f"[c5 n={n}] preflight done: outer_exit={preflight_receipt['outer_exit_code']} "
                f"watchdog={preflight_receipt['watchdog_timed_out']} "
                f"status={preflight_receipt['invocation_status']} "
                f"wall={preflight_receipt['wall_seconds']:.3f}s",
                flush=True,
            )

        remaining_for_rotated = max(0.0, dim_budget - (time.monotonic() - dim_t0))
        preflight_watchdog_hit = bool(
            preflight_receipt is not None and preflight_receipt["watchdog_timed_out"]
        )

        if preflight_watchdog_hit or remaining_for_rotated <= 0.0:
            rotated_receipt: dict[str, Any] = {
                "mode": "rotated",
                "skipped_due_to_preflight_budget_exhaustion": True,
                "remaining_budget_before_rotated_sec": round(remaining_for_rotated, 6),
                "outer_exit_code": None,
                "outer_exit_zero": not preflight_watchdog_hit,
                "watchdog_timed_out": False,
                "sigkill_used": False,
                "wall_seconds": 0.0,
                "invocation_status": "INCOMPLETE",
                "protocol_budget_exhausted": True,
                "all_arms_all_retained_complete_ok": False,
                "winner_arm_among_comparable_complete_only": None,
                "raw_json": None,
                "parse_error": None,
                "stdout": None,
                "stderr": None,
            }
            rotated_parsed: dict[str, Any] | None = None
            print(
                f"[c5 n={n}] skipping rotated: dimension budget exhausted during preflight "
                f"(remaining={remaining_for_rotated:.3f}s)",
                flush=True,
            )
        else:
            print(
                f"[c5 n={n}] starting rotated ({warmups}w+{retained}r, "
                f"integration_cap={integration_cap}s, remaining_dim_budget={remaining_for_rotated:.1f}s)",
                flush=True,
            )
            rotated_receipt, rotated_parsed = run_phase(
                binary=binary,
                n=n,
                mode="rotated",
                integration_cap_sec=integration_cap,
                dimension_cap_sec=remaining_for_rotated,
                warmups=warmups,
                retained=retained,
                out_json=raw_dir / f"c5_n{n}_rotated.json",
                log_dir=log_dir,
                watchdog_grace_sec=watchdog_grace_sec,
                env=env,
            )
            print(
                f"[c5 n={n}] rotated done: outer_exit={rotated_receipt['outer_exit_code']} "
                f"watchdog={rotated_receipt['watchdog_timed_out']} "
                f"status={rotated_receipt['invocation_status']} "
                f"wall={rotated_receipt['wall_seconds']:.3f}s",
                flush=True,
            )

        total_dim_wall = time.monotonic() - dim_t0
        dim_finished_utc = utc_now_iso()
        host_after = capture_host_snapshot()

        preflight_outer_ok = (
            bool(preflight_receipt["outer_exit_zero"]) if preflight_receipt is not None else None
        )
        rotated_outer_ok = bool(rotated_receipt["outer_exit_zero"])
        outer_exit_zero = (preflight_outer_ok is not False) and rotated_outer_ok
        any_watchdog_timeout = bool(
            preflight_watchdog_hit or rotated_receipt["watchdog_timed_out"]
        )

        rot_inv_status = (
            str(rotated_parsed["invocation_status"]) if rotated_parsed else "INCOMPLETE"
        )
        rot_budget_exhausted = (
            bool(rotated_parsed.get("protocol_budget_exhausted", True))
            if rotated_parsed
            else True
        )

        if (
            not outer_exit_zero
            or any_watchdog_timeout
            or rotated_parsed is None
            or rot_budget_exhausted
            or rot_inv_status == "INCOMPLETE"
        ):
            dimension_protocol_status = "INCOMPLETE"
        elif rot_inv_status == "PROTOCOL_COMPLETE_ALL_ARMS_OK":
            dimension_protocol_status = "PROTOCOL_COMPLETE_ALL_ARMS_OK"
        elif rot_inv_status == "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES":
            dimension_protocol_status = "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES"
        else:
            dimension_protocol_status = "INCOMPLETE"

        solver_complete_ok = dimension_protocol_status == "PROTOCOL_COMPLETE_ALL_ARMS_OK"

        dim_arm_summaries: list[dict[str, Any]] = []
        if rotated_parsed and isinstance(rotated_parsed.get("arm_summaries"), list):
            for arm_sum in rotated_parsed["arm_summaries"]:
                row = {
                    "n": n,
                    "arm": arm_sum["arm"],
                    "arm_index": arm_sum["arm_index"],
                    "threads": arm_sum["threads"],
                    "outer_exit_zero": outer_exit_zero,
                    "dimension_protocol_status": dimension_protocol_status,
                    "retained_target": arm_sum["retained_target"],
                    "retained_complete_ok_count": arm_sum["retained_complete_ok_count"],
                    "reached_t_end_all_retained": arm_sum["reached_t_end_all_retained"],
                    "terminal_state_counts": arm_sum["terminal_state_counts"],
                    "retained_terminal_state_counts": arm_sum["retained_terminal_state_counts"],
                    "median_seconds_complete_only": arm_sum["median_seconds_complete_only"],
                    "raw_median_seconds_all_finished_diagnostic": arm_sum[
                        "raw_median_seconds_all_finished_diagnostic"
                    ],
                    "comparable_to_dense_for_winner": arm_sum["comparable_to_dense_for_winner"],
                    "valid_speedup_vs_dense": arm_sum["valid_speedup_vs_dense"],
                    "winner_comparison_refusal_reason": arm_sum["winner_comparison_refusal_reason"],
                    "endpoint_wrms_diff_vs_dense_in_tol_units": arm_sum[
                        "endpoint_wrms_diff_vs_dense_in_tol_units"
                    ],
                    "stored_f64_model": arm_sum["stored_f64_model"],
                }
                dim_arm_summaries.append(row)
                summary_table.append(row)
        else:
            for arm_spec in spec_arms:
                row = {
                    "n": n,
                    "arm": arm_spec["name"],
                    "arm_index": arm_spec["index"],
                    "threads": arm_spec["threads"],
                    "outer_exit_zero": outer_exit_zero,
                    "dimension_protocol_status": dimension_protocol_status,
                    "retained_target": retained,
                    "retained_complete_ok_count": 0,
                    "reached_t_end_all_retained": False,
                    "terminal_state_counts": {
                        "COMPLETE_OK": 0,
                        "GMRES_EXHAUSTED": 0,
                        "SOLVER_ERROR_OTHER": 0,
                        "NUMERICAL_STAGNATION": 0,
                        "TIMEOUT_INCOMPLETE": 0,
                        "PROTOCOL_INCOMPLETE": warmups + retained,
                    },
                    "retained_terminal_state_counts": {
                        "COMPLETE_OK": 0,
                        "GMRES_EXHAUSTED": 0,
                        "SOLVER_ERROR_OTHER": 0,
                        "NUMERICAL_STAGNATION": 0,
                        "TIMEOUT_INCOMPLETE": 0,
                        "PROTOCOL_INCOMPLETE": retained,
                    },
                    "median_seconds_complete_only": None,
                    "raw_median_seconds_all_finished_diagnostic": None,
                    "comparable_to_dense_for_winner": False,
                    "valid_speedup_vs_dense": None,
                    "winner_comparison_refusal_reason": (
                        "rotated phase did not produce structured results (budget exhausted or watchdog kill)"
                    ),
                    "endpoint_wrms_diff_vs_dense_in_tol_units": None,
                    "stored_f64_model": (
                        3 * n * n if arm_spec["name"] == "dense" else 6 * 61 * n
                    ),
                }
                dim_arm_summaries.append(row)
                summary_table.append(row)

        dimension_records.append(
            {
                "n": n,
                "dimension_started_utc": dim_started_utc,
                "dimension_finished_utc": dim_finished_utc,
                "integration_cap_sec": integration_cap,
                "dimension_budget_seconds": dim_budget,
                "preflight_enabled": do_preflight,
                "preflight_elapsed_subtracted_seconds": round(preflight_elapsed, 6),
                "remaining_budget_for_rotated_seconds": round(remaining_for_rotated, 6),
                "total_dimension_wall_seconds": round(total_dim_wall, 6),
                "outer_exit_zero": outer_exit_zero,
                "preflight_outer_exit_zero": preflight_outer_ok,
                "rotated_outer_exit_zero": rotated_outer_ok,
                "any_watchdog_timeout": any_watchdog_timeout,
                "solver_complete_ok": solver_complete_ok,
                "dimension_protocol_status": dimension_protocol_status,
                "winner_arm_among_comparable_complete_only": (
                    rotated_parsed.get("winner_arm_among_comparable_complete_only")
                    if rotated_parsed
                    else None
                ),
                "preflight": preflight_receipt,
                "preflight_arm_summaries": (
                    preflight_parsed.get("arm_summaries") if preflight_parsed else None
                ),
                "rotated": rotated_receipt,
                "arm_summaries": dim_arm_summaries,
                "host_before": host_before,
                "host_after": host_after,
            }
        )

    total_campaign_wall = time.monotonic() - campaign_t0
    campaign_finished_utc = utc_now_iso()

    full_matrix = len(selected_dims) == len(spec_dims)
    all_outer_exit_zero = all(d["outer_exit_zero"] for d in dimension_records)
    all_solver_complete_ok = full_matrix and all(
        d["solver_complete_ok"] for d in dimension_records
    )

    if not full_matrix or any(
        d["dimension_protocol_status"] == "INCOMPLETE" for d in dimension_records
    ):
        overall_protocol_status = "INCOMPLETE"
    elif all_solver_complete_ok:
        overall_protocol_status = "PROTOCOL_COMPLETE_ALL_ARMS_OK"
    else:
        overall_protocol_status = "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES"

    payload = {
        "schema": "vigilode.c5-sharded-result.v1",
        "unit": "VIGILODE-OWNER-DECISIONS-20261206",
        "date_kst": "2026-12-06",
        "source_contract": spec["source_contract"],
        "profile": spec["profile"],
        "unmodified_solver_semantics": True,
        "legacy_test_files_modified": False,
        "script_exit_code_semantics": (
            "Exit code 0 means the bounded sharded measurement harness executed all invocations "
            "without subprocess crash or OS watchdog kill and wrote this receipt; it NEVER implies "
            "solver_complete_ok or PASS."
        ),
        "campaign_started_utc": campaign_started_utc,
        "campaign_finished_utc": campaign_finished_utc,
        "total_campaign_wall_seconds": round(total_campaign_wall, 6),
        "full_6_dimension_matrix_executed": full_matrix,
        "executed_dimensions": [int(d["n"]) for d in selected_dims],
        "all_dimensions_outer_exit_zero": all_outer_exit_zero,
        "all_dimensions_solver_complete_ok": all_solver_complete_ok,
        "overall_protocol_status": overall_protocol_status,
        "binary": {"path": str(binary), "bytes": bin_bytes, "sha256": bin_sha},
        "spec": {"path": str(spec_path), "bytes": spec_bytes, "sha256": spec_sha},
        "raw_dir": str(raw_dir),
        "env_controls": {
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "par6_local_rayon_pool": 6,
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "CARGO_NET_OFFLINE": "true",
            "watchdog_grace_seconds": watchdog_grace_sec,
            "sigterm_grace_seconds": SIGTERM_GRACE_SECONDS,
            "gzip_threshold_bytes": GZIP_THRESHOLD_BYTES,
        },
        "dimensions_summary_table": summary_table,
        "dimensions": dimension_records,
    }
    write_json(out_path, payload)
    print_summary_table(summary_table)
    print(
        f"\nC5_SHARDED_SUMMARY overall_protocol_status={overall_protocol_status} "
        f"all_outer_exit_zero={all_outer_exit_zero} "
        f"all_solver_complete_ok={all_solver_complete_ok} "
        f"wall={total_campaign_wall:.3f}s out={out_path}",
        flush=True,
    )
    return 0 if all_outer_exit_zero else 1


if __name__ == "__main__":
    sys.exit(main())
