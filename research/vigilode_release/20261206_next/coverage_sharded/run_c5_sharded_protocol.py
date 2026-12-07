#!/usr/bin/env python3
"""Execute the Decision 3 (`PROFILED_SHARDED_COVERAGE`) sharded protocol for
`ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved`.

Invokes the compiled `--profile measurement` `c5_profiled_sharded_runner` binary
under exact Decision 3 per-dimension budgets and fixed thread environment:
- `n in [25, 50, 100, 200]`: `60s`/integration, `2700s` (`45m`)/dimension, no preflight
- `n = 400`: `180s`/integration, `5400s` (`90m`)/dimension, 1-rep preflight + 9-rep rotation
- `n = 800`: `600s`/integration, `10800s` (`3h`)/dimension, 1-rep preflight + 9-rep rotation
- Fixed env: `RAYON_NUM_THREADS=6` explicitly for `mf_independent_par6` and
  `mf_independent_r10_par6`; `RAYON_NUM_THREADS=1` for the other 4 arms;
  `OMP_NUM_THREADS=OPENBLAS_NUM_THREADS=MKL_NUM_THREADS=1`.
- Original rotated 9-rep schedule: `for rep in range(9): for k in range(6): a = (k + rep) % 6`,
  discarding warmups `rep in {0, 1}` and retaining `rep in {2..8}` (`7` retained reps).
- Enforces strict anti-conflation ranking: `median_seconds` is computed ONLY when all 7
  retained reps finish `COMPLETE_OK`; `speedup_vs_dense` and
  `endpoint_wrms_diff_vs_dense_in_tol_units` are computed ONLY when BOTH `dense` and the arm
  are `COMPLETE_OK` across all 7 retained reps.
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

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-next-20261206")
PRESERVED_TARGET = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-release-next/target"
)
DEFAULT_RUNNER_BIN = (
    PRESERVED_TARGET / "measurement/examples/c5_profiled_sharded_runner"
)
COV_DIR = WT / "research/vigilode_release/20261206_next/coverage_sharded"
DEFAULT_OUT = COV_DIR / "C5_SHARDED_PROTOCOL_RESULT.json"
DEFAULT_RAW_DIR = COV_DIR / "raw"
DEFAULT_LOG_DIR = COV_DIR / "logs" / "c5_sharded"

MAX_RAW_BYTES = 10 * 1024 * 1024
TOTAL_REPS = 9
WARMUP_REPS = 2
RETAINED_REPS = TOTAL_REPS - WARMUP_REPS

ARMS: list[tuple[str, int]] = [
    ("dense", 1),
    ("mf_independent_seq", 1),
    ("mf_independent_par6", 6),
    ("mf_independent_r10_seq", 1),
    ("mf_independent_r10_par6", 6),
    ("mf_block", 1),
]

DIM_CONFIGS: dict[int, dict[str, Any]] = {
    25: {
        "integration_cap_seconds": 60.0,
        "dimension_cap_seconds": 2700.0,
        "preflight": False,
    },
    50: {
        "integration_cap_seconds": 60.0,
        "dimension_cap_seconds": 2700.0,
        "preflight": False,
    },
    100: {
        "integration_cap_seconds": 60.0,
        "dimension_cap_seconds": 2700.0,
        "preflight": False,
    },
    200: {
        "integration_cap_seconds": 60.0,
        "dimension_cap_seconds": 2700.0,
        "preflight": False,
    },
    400: {
        "integration_cap_seconds": 180.0,
        "dimension_cap_seconds": 5400.0,
        "preflight": True,
    },
    800: {
        "integration_cap_seconds": 600.0,
        "dimension_cap_seconds": 10800.0,
        "preflight": True,
    },
}

VALID_RUNNER_TERMINAL_STATES = {
    "COMPLETE_OK",
    "NUMERICAL_STAGNATION",
    "GMRES_EXHAUSTED",
    "SOLVER_ERROR_OTHER",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def rel_or_abs(path: pathlib.Path) -> str:
    try:
        return str(path.relative_to(WT))
    except ValueError:
        return str(path)


def finalize_log(path: pathlib.Path) -> tuple[dict[str, Any], bytes]:
    raw = path.read_bytes()
    raw_sha = sha256_bytes(raw)
    raw_len = len(raw)
    if raw_len > MAX_RAW_BYTES:
        gz_path = path.with_suffix(path.suffix + ".gz")
        with gzip.open(gz_path, "wb", compresslevel=6) as gz:
            gz.write(raw)
        path.unlink()
        meta = {
            "path": rel_or_abs(gz_path),
            "compressed": True,
            "uncompressed_bytes": raw_len,
            "uncompressed_sha256": raw_sha,
            "compressed_bytes": gz_path.stat().st_size,
        }
        return meta, raw
    meta = {
        "path": rel_or_abs(path),
        "compressed": False,
        "uncompressed_bytes": raw_len,
        "uncompressed_sha256": raw_sha,
    }
    return meta, raw


def parse_progress_lines(stderr_raw: bytes) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    for line in stderr_raw.decode("utf-8", errors="replace").splitlines():
        if line.startswith("PROGRESS "):
            try:
                parsed = json.loads(line[len("PROGRESS ") :])
                if isinstance(parsed, dict):
                    out.append(parsed)
            except json.JSONDecodeError:
                pass
    return out


def c5_median(values: list[float]) -> float:
    ordered = sorted(values)
    return ordered[len(ordered) // 2]


def build_arm_env(threads: int) -> dict[str, str]:
    rayon_threads = "6" if threads == 6 else "1"
    return {
        "CARGO_TARGET_DIR": str(PRESERVED_TARGET),
        "CARGO_BUILD_JOBS": "2",
        "RUST_TEST_THREADS": "1",
        "RAYON_NUM_THREADS": rayon_threads,
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "CARGO_NET_OFFLINE": "true",
    }


def invoke_c5_runner(
    *,
    runner_bin: pathlib.Path,
    n: int,
    arm: str,
    threads: int,
    label: str,
    integration_cap_s: float,
    remaining_dim_s: float,
    progress_interval_ms: int,
    raw_receipt_path: pathlib.Path,
    log_dir: pathlib.Path,
    ref_endpoint_in: pathlib.Path | None,
    endpoint_out: pathlib.Path | None,
) -> dict[str, Any]:
    log_dir.mkdir(parents=True, exist_ok=True)
    raw_receipt_path.parent.mkdir(parents=True, exist_ok=True)
    if raw_receipt_path.exists():
        raw_receipt_path.unlink()

    truncated_by_dimension_cap = remaining_dim_s < integration_cap_s
    effective_cap = max(0.001, min(integration_cap_s, remaining_dim_s))

    argv = [
        str(runner_bin),
        "--n",
        str(n),
        "--arm",
        arm,
        "--progress-interval-ms",
        str(progress_interval_ms),
        "--out",
        str(raw_receipt_path),
    ]
    if ref_endpoint_in is not None and ref_endpoint_in.is_file():
        argv.extend(["--ref-endpoint-in", str(ref_endpoint_in)])
    if endpoint_out is not None:
        argv.extend(["--endpoint-out", str(endpoint_out)])

    fixed_env = build_arm_env(threads)
    proc_env = os.environ.copy()
    proc_env.update(fixed_env)

    stdout_path = log_dir / f"{label}.stdout.log"
    stderr_path = log_dir / f"{label}.stderr.log"

    t0 = time.monotonic()
    timed_out = False
    with stdout_path.open("wb") as fout, stderr_path.open("wb") as ferr:
        proc = subprocess.Popen(
            argv,
            cwd=str(WT),
            env=proc_env,
            stdout=fout,
            stderr=ferr,
            start_new_session=True,
        )
        try:
            exit_code = proc.wait(timeout=effective_cap)
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(proc.pid, signal.SIGTERM)
            except ProcessLookupError:
                pass
            try:
                exit_code = proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                exit_code = proc.wait()
    wall = time.monotonic() - t0

    stdout_meta, _stdout_raw = finalize_log(stdout_path)
    stderr_meta, stderr_raw = finalize_log(stderr_path)
    progress_lines = parse_progress_lines(stderr_raw)
    first_prog = progress_lines[0] if progress_lines else None
    last_prog = progress_lines[-1] if progress_lines else None
    max_prog_stagnation = max(
        (int(p.get("stagnation_t_plus_hh_eq_t") or 0) for p in progress_lines),
        default=0,
    )

    runner_receipt: dict[str, Any] | None = None
    if not timed_out and raw_receipt_path.is_file():
        try:
            parsed = json.loads(raw_receipt_path.read_text(encoding="utf-8"))
            if isinstance(parsed, dict):
                runner_receipt = parsed
        except json.JSONDecodeError:
            runner_receipt = None

    if timed_out:
        if max_prog_stagnation > 0:
            terminal_state = "NUMERICAL_STAGNATION"
        elif truncated_by_dimension_cap:
            terminal_state = "PROTOCOL_INCOMPLETE"
        else:
            terminal_state = "TIMEOUT_INCOMPLETE"
    elif exit_code == 0 and runner_receipt is not None:
        raw_state = str(runner_receipt.get("terminal_state", "SOLVER_ERROR_OTHER"))
        if int(runner_receipt.get("stagnation_t_plus_hh_eq_t") or 0) > 0:
            terminal_state = "NUMERICAL_STAGNATION"
        elif raw_state in VALID_RUNNER_TERMINAL_STATES:
            terminal_state = raw_state
        else:
            terminal_state = "SOLVER_ERROR_OTHER"
    else:
        terminal_state = "SOLVER_ERROR_OTHER"

    reached_t_end = (
        bool(runner_receipt.get("reached_t_end", False))
        if runner_receipt is not None
        else False
    )
    solver_target_time_success = terminal_state == "COMPLETE_OK"

    steps_work: dict[str, Any] | None
    if runner_receipt is not None:
        steps_work = runner_receipt.get("steps")
    elif last_prog is not None:
        steps_work = {
            "linear_solves": last_prog.get("linear_solves"),
            "linear_iterations": last_prog.get("linear_iterations"),
            "jvp_calls": last_prog.get("jvp_calls"),
            "lu": last_prog.get("lu"),
        }
    else:
        steps_work = None

    stagnation_count = (
        int(runner_receipt["stagnation_t_plus_hh_eq_t"])
        if runner_receipt is not None and "stagnation_t_plus_hh_eq_t" in runner_receipt
        else max_prog_stagnation
    )

    return {
        "label": label,
        "n": n,
        "arm": arm,
        "threads": threads,
        "rayon_num_threads_env": fixed_env["RAYON_NUM_THREADS"],
        "integration_cap_seconds": integration_cap_s,
        "effective_cap_seconds": round(effective_cap, 6),
        "truncated_by_dimension_cap": truncated_by_dimension_cap,
        "executed": True,
        "process_exit_code": exit_code,
        "timed_out": timed_out,
        "terminal_state": terminal_state,
        "original_c5_outer_exit_would_be_zero": (
            bool(runner_receipt.get("original_c5_outer_exit_would_be_zero", True))
            if runner_receipt is not None
            else True
        ),
        "reached_t_end": reached_t_end,
        "solver_target_time_success": solver_target_time_success,
        "status": (
            runner_receipt.get("status")
            if runner_receipt is not None
            else (
                f"TIMEOUT_{int(effective_cap)}S"
                if timed_out
                else f"PROCESS_EXIT_{exit_code}"
            )
        ),
        "error_detail": (
            runner_receipt.get("error_detail") if runner_receipt is not None else None
        ),
        "seconds": (
            float(runner_receipt["seconds"])
            if runner_receipt is not None and runner_receipt.get("seconds") is not None
            else None
        ),
        "wall_seconds": round(wall, 6),
        "setup_seconds": (
            runner_receipt.get("setup_seconds")
            if runner_receipt is not None
            else (first_prog.get("setup_seconds") if first_prog else None)
        ),
        "h0": (
            runner_receipt.get("h0")
            if runner_receipt is not None
            else (first_prog.get("h0") if first_prog else None)
        ),
        "jacobian_norm_bound": (
            runner_receipt.get("jacobian_norm_bound")
            if runner_receipt is not None
            else (first_prog.get("bound") if first_prog else None)
        ),
        "t_reached": (
            runner_receipt.get("t_reached")
            if runner_receipt is not None
            else (last_prog.get("t") if last_prog else None)
        ),
        "attempts": (
            runner_receipt.get("attempts")
            if runner_receipt is not None
            else (last_prog.get("attempts") if last_prog else None)
        ),
        "accepted_decisions": (
            runner_receipt.get("accepted_decisions")
            if runner_receipt is not None
            else (last_prog.get("accepted_decisions") if last_prog else None)
        ),
        "rejected_decisions": (
            runner_receipt.get("rejected_decisions")
            if runner_receipt is not None
            else (last_prog.get("rejected_decisions") if last_prog else None)
        ),
        "stagnation_t_plus_hh_eq_t": stagnation_count,
        "linear_iterations": (
            steps_work.get("linear_iterations") if isinstance(steps_work, dict) else None
        ),
        "endpoint_wrms_diff_vs_dense_in_tol_units": (
            runner_receipt.get("endpoint_wrms_diff_vs_dense_in_tol_units")
            if runner_receipt is not None
            else None
        ),
        "startup": (
            runner_receipt.get("startup")
            if runner_receipt is not None
            else (first_prog.get("startup") if first_prog else None)
        ),
        "steps": steps_work,
        "stored_f64_model": 3 * n * n if arm == "dense" else 6 * 61 * n,
        "raw_receipt_path": (
            rel_or_abs(raw_receipt_path) if raw_receipt_path.is_file() else None
        ),
        "progress_count": len(progress_lines),
        "last_progress": last_prog,
        "stdout": stdout_meta,
        "stderr": stderr_meta,
    }


def classify_arm_aggregate_state(
    *,
    skipped_reason: str | None,
    preflight_rec: dict[str, Any] | None,
    warmup_recs: list[dict[str, Any]],
    retained_recs: list[dict[str, Any]],
) -> tuple[str, bool, int]:
    if skipped_reason is not None:
        if (
            preflight_rec is not None
            and preflight_rec.get("terminal_state") == "NUMERICAL_STAGNATION"
        ):
            return "NUMERICAL_STAGNATION", False, 0
        return "TIMEOUT_INCOMPLETE", False, 0

    retained_ok = sum(
        1
        for r in retained_recs
        if r.get("terminal_state") == "COMPLETE_OK" and r.get("seconds") is not None
    )
    all_7_ok = len(retained_recs) == RETAINED_REPS and retained_ok == RETAINED_REPS
    if all_7_ok:
        return "COMPLETE_OK", True, retained_ok

    retained_states = [str(r.get("terminal_state")) for r in retained_recs]
    all_states = [str(r.get("terminal_state")) for r in warmup_recs] + retained_states

    for priority_state in (
        "PROTOCOL_INCOMPLETE",
        "NUMERICAL_STAGNATION",
        "TIMEOUT_INCOMPLETE",
        "GMRES_EXHAUSTED",
        "SOLVER_ERROR_OTHER",
    ):
        if priority_state in retained_states:
            return priority_state, False, retained_ok
    for priority_state in (
        "PROTOCOL_INCOMPLETE",
        "NUMERICAL_STAGNATION",
        "TIMEOUT_INCOMPLETE",
        "GMRES_EXHAUSTED",
        "SOLVER_ERROR_OTHER",
    ):
        if priority_state in all_states:
            return priority_state, False, retained_ok
    return "PROTOCOL_INCOMPLETE", False, retained_ok


def run_dimension(
    *,
    n: int,
    runner_bin: pathlib.Path,
    progress_interval_ms: int,
    raw_dir: pathlib.Path,
    log_dir: pathlib.Path,
) -> dict[str, Any]:
    cfg = DIM_CONFIGS[n]
    int_cap = float(cfg["integration_cap_seconds"])
    dim_cap = float(cfg["dimension_cap_seconds"])
    do_preflight = bool(cfg["preflight"])

    dim_raw_dir = raw_dir / f"n{n}"
    dim_log_dir = log_dir / f"n{n}"
    dim_raw_dir.mkdir(parents=True, exist_ok=True)
    dim_log_dir.mkdir(parents=True, exist_ok=True)
    dense_ref_path = dim_raw_dir / f"dense_ref_n{n}.json"
    if dense_ref_path.exists():
        dense_ref_path.unlink()

    started_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    dim_t0 = time.monotonic()
    dim_cap_exhausted = False

    preflight_records: dict[str, dict[str, Any]] = {}
    preflight_skip_reasons: dict[str, str] = {}

    if do_preflight:
        print(
            f"=== n={n}: starting 1-rep preflight (cap={int_cap}s/arm, dim_cap={dim_cap}s) ===",
            flush=True,
        )
        for arm_name, threads in ARMS:
            remaining_dim = dim_cap - (time.monotonic() - dim_t0)
            if dim_cap_exhausted or remaining_dim <= 0.0:
                dim_cap_exhausted = True
                rec = {
                    "label": f"n{n}_preflight_{arm_name}",
                    "n": n,
                    "arm": arm_name,
                    "threads": threads,
                    "rayon_num_threads_env": "6" if threads == 6 else "1",
                    "executed": False,
                    "timed_out": False,
                    "terminal_state": "PROTOCOL_INCOMPLETE",
                    "reason": "dimension_cap_exhausted_before_preflight",
                    "original_c5_outer_exit_would_be_zero": True,
                    "reached_t_end": False,
                    "solver_target_time_success": False,
                    "wall_seconds": 0.0,
                    "seconds": None,
                    "t_reached": None,
                    "attempts": None,
                    "linear_iterations": None,
                    "last_progress": None,
                }
                preflight_records[arm_name] = rec
                print(
                    f"  [n={n} preflight {arm_name}] PROTOCOL_INCOMPLETE (dim cap exhausted)",
                    flush=True,
                )
                continue

            ep_out = (
                dense_ref_path
                if (arm_name == "dense" and not dense_ref_path.exists())
                else None
            )
            ep_in = dense_ref_path if dense_ref_path.is_file() else None
            rec = invoke_c5_runner(
                runner_bin=runner_bin,
                n=n,
                arm=arm_name,
                threads=threads,
                label=f"n{n}_preflight_{arm_name}",
                integration_cap_s=int_cap,
                remaining_dim_s=remaining_dim,
                progress_interval_ms=progress_interval_ms,
                raw_receipt_path=dim_raw_dir / f"preflight_{arm_name}.json",
                log_dir=dim_log_dir,
                ref_endpoint_in=ep_in,
                endpoint_out=ep_out,
            )
            preflight_records[arm_name] = rec
            t_state = rec["terminal_state"]
            if t_state == "PROTOCOL_INCOMPLETE":
                dim_cap_exhausted = True
            elif t_state == "TIMEOUT_INCOMPLETE":
                preflight_skip_reasons[arm_name] = (
                    "SKIPPED_AFTER_PREFLIGHT_TIMEOUT_INCOMPLETE"
                )
            elif t_state == "NUMERICAL_STAGNATION" and rec["timed_out"]:
                preflight_skip_reasons[arm_name] = (
                    "SKIPPED_AFTER_PREFLIGHT_NUMERICAL_STAGNATION_TIMEOUT"
                )
            print(
                f"  [n={n} preflight {arm_name}] state={t_state} wall={rec['wall_seconds']:.3f}s "
                f"t={rec['t_reached']} att={rec['attempts']} lin_iter={rec['linear_iterations']}",
                flush=True,
            )

    print(
        f"=== n={n}: starting 9-rep rotated protocol (2 warmup + 7 retained, cap={int_cap}s/run, dim_cap={dim_cap}s) ===",
        flush=True,
    )
    rotation_log: list[dict[str, Any]] = []
    arm_rep_records: dict[str, list[dict[str, Any]]] = {name: [] for name, _ in ARMS}

    for rep in range(TOTAL_REPS):
        is_warmup = rep < WARMUP_REPS
        for k in range(len(ARMS)):
            a = (k + rep) % len(ARMS)
            arm_name, threads = ARMS[a]

            if arm_name in preflight_skip_reasons:
                skip_reason = preflight_skip_reasons[arm_name]
                pref_state = preflight_records[arm_name]["terminal_state"]
                rec = {
                    "rep": rep,
                    "is_warmup": is_warmup,
                    "rotation_pos": k,
                    "arm_index": a,
                    "n": n,
                    "arm": arm_name,
                    "threads": threads,
                    "rayon_num_threads_env": "6" if threads == 6 else "1",
                    "executed": False,
                    "skipped": True,
                    "skip_reason": skip_reason,
                    "terminal_state": pref_state,
                    "original_c5_outer_exit_would_be_zero": True,
                    "reached_t_end": False,
                    "solver_target_time_success": False,
                    "seconds": None,
                    "wall_seconds": 0.0,
                }
                arm_rep_records[arm_name].append(rec)
                rotation_log.append(
                    {
                        "rep": rep,
                        "rotation_pos": k,
                        "arm": arm_name,
                        "executed": False,
                        "skipped": True,
                        "terminal_state": pref_state,
                        "skip_reason": skip_reason,
                    }
                )
                continue

            remaining_dim = dim_cap - (time.monotonic() - dim_t0)
            if dim_cap_exhausted or remaining_dim <= 0.0:
                dim_cap_exhausted = True
                rec = {
                    "rep": rep,
                    "is_warmup": is_warmup,
                    "rotation_pos": k,
                    "arm_index": a,
                    "n": n,
                    "arm": arm_name,
                    "threads": threads,
                    "rayon_num_threads_env": "6" if threads == 6 else "1",
                    "executed": False,
                    "skipped": False,
                    "terminal_state": "PROTOCOL_INCOMPLETE",
                    "reason": "dimension_cap_exhausted",
                    "original_c5_outer_exit_would_be_zero": True,
                    "reached_t_end": False,
                    "solver_target_time_success": False,
                    "seconds": None,
                    "wall_seconds": 0.0,
                }
                arm_rep_records[arm_name].append(rec)
                rotation_log.append(
                    {
                        "rep": rep,
                        "rotation_pos": k,
                        "arm": arm_name,
                        "executed": False,
                        "skipped": False,
                        "terminal_state": "PROTOCOL_INCOMPLETE",
                        "reason": "dimension_cap_exhausted",
                    }
                )
                continue

            ep_out = (
                dense_ref_path
                if (arm_name == "dense" and not dense_ref_path.exists())
                else None
            )
            ep_in = dense_ref_path if dense_ref_path.is_file() else None
            label = f"n{n}_rep{rep}_k{k}_{arm_name}"
            rec = invoke_c5_runner(
                runner_bin=runner_bin,
                n=n,
                arm=arm_name,
                threads=threads,
                label=label,
                integration_cap_s=int_cap,
                remaining_dim_s=remaining_dim,
                progress_interval_ms=progress_interval_ms,
                raw_receipt_path=dim_raw_dir / f"rep{rep}_{arm_name}.json",
                log_dir=dim_log_dir,
                ref_endpoint_in=ep_in,
                endpoint_out=ep_out,
            )
            rec["rep"] = rep
            rec["is_warmup"] = is_warmup
            rec["rotation_pos"] = k
            rec["arm_index"] = a
            rec["skipped"] = False
            if rec["terminal_state"] == "PROTOCOL_INCOMPLETE":
                dim_cap_exhausted = True
            arm_rep_records[arm_name].append(rec)
            rotation_log.append(
                {
                    "rep": rep,
                    "rotation_pos": k,
                    "arm": arm_name,
                    "executed": True,
                    "skipped": False,
                    "terminal_state": rec["terminal_state"],
                    "seconds": rec["seconds"],
                    "wall_seconds": rec["wall_seconds"],
                }
            )
            print(
                f"  [n={n} rep={rep} k={k} {arm_name}] state={rec['terminal_state']} "
                f"sec={rec['seconds']} wall={rec['wall_seconds']:.3f}s t={rec['t_reached']}",
                flush=True,
            )

    dim_wall = time.monotonic() - dim_t0
    finished_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    # Pass 1: per-arm aggregate terminal state and medians (only when all 7 retained reps are COMPLETE_OK)
    arm_prelim: dict[str, dict[str, Any]] = {}
    for arm_name, threads in ARMS:
        recs = arm_rep_records[arm_name]
        warmup_recs = [r for r in recs if r["rep"] < WARMUP_REPS]
        retained_recs = [r for r in recs if r["rep"] >= WARMUP_REPS]
        skipped_reason = preflight_skip_reasons.get(arm_name)
        pref_rec = preflight_records.get(arm_name)

        agg_state, all_7_ok, retained_ok_count = classify_arm_aggregate_state(
            skipped_reason=skipped_reason,
            preflight_rec=pref_rec,
            warmup_recs=warmup_recs,
            retained_recs=retained_recs,
        )

        if all_7_ok:
            retained_seconds = [float(r["seconds"]) for r in retained_recs]
            retained_wall_seconds = [float(r["wall_seconds"]) for r in retained_recs]
            med_sec: float | None = c5_median(retained_seconds)
            med_wall: float | None = c5_median(retained_wall_seconds)
            min_sec: float | None = min(retained_seconds)
            max_sec: float | None = max(retained_seconds)
        else:
            retained_seconds = []
            retained_wall_seconds = []
            med_sec = None
            med_wall = None
            min_sec = None
            max_sec = None

        executed_recs = [r for r in recs if r.get("executed")]
        last_exec = executed_recs[-1] if executed_recs else pref_rec
        rotation_status = (
            skipped_reason
            if skipped_reason is not None
            else (
                "COMPLETE_9_REPS"
                if len(executed_recs) == TOTAL_REPS
                else "INCOMPLETE_DIMENSION_CAP"
            )
        )
        preflight_status: str | None
        if not do_preflight:
            preflight_status = None
        elif pref_rec is None:
            preflight_status = "PROTOCOL_INCOMPLETE"
        elif pref_rec["terminal_state"] == "TIMEOUT_INCOMPLETE":
            preflight_status = "PREFLIGHT_TIMEOUT_INCOMPLETE"
        else:
            preflight_status = str(pref_rec["terminal_state"])

        arm_prelim[arm_name] = {
            "n": n,
            "arm": arm_name,
            "threads": threads,
            "rayon_num_threads_env": "6" if threads == 6 else "1",
            "terminal_state": agg_state,
            "preflight_status": preflight_status,
            "rotation_status": rotation_status,
            "original_c5_outer_exit_would_be_zero": True,
            "solver_target_time_success": all_7_ok,
            "all_7_retained_complete_ok": all_7_ok,
            "warmups": WARMUP_REPS,
            "retained_reps_expected": RETAINED_REPS,
            "retained_reps_executed": sum(
                1 for r in retained_recs if r.get("executed")
            ),
            "retained_complete_ok_count": retained_ok_count,
            "warmup_terminal_states": [r["terminal_state"] for r in warmup_recs],
            "retained_terminal_states": [r["terminal_state"] for r in retained_recs],
            "median_seconds": med_sec,
            "median_wall_seconds": med_wall,
            "min_retained_seconds": min_sec,
            "max_retained_seconds": max_sec,
            "retained_seconds": retained_seconds if all_7_ok else None,
            "last_exec": last_exec,
            "retained_recs": retained_recs,
            "preflight": pref_rec,
            "reps": recs,
        }

    # Pass 2: strict anti-conflation dense comparison & timing ranking
    dense_ok = bool(arm_prelim["dense"]["all_7_retained_complete_ok"])
    dense_med = arm_prelim["dense"]["median_seconds"]

    arm_rows: list[dict[str, Any]] = []
    for arm_name, threads in ARMS:
        p = arm_prelim[arm_name]
        all_7_ok = bool(p["all_7_retained_complete_ok"])
        arm_med = p["median_seconds"]
        last_exec = p["last_exec"]
        retained_recs = p["retained_recs"]

        if (
            all_7_ok
            and dense_ok
            and arm_med is not None
            and dense_med is not None
            and arm_med > 0.0
        ):
            comparable = True
            exclusion_reason = None
            speedup_vs_dense: float | None = dense_med / arm_med
            wrms_vals = [
                float(r["endpoint_wrms_diff_vs_dense_in_tol_units"])
                for r in retained_recs
                if r.get("endpoint_wrms_diff_vs_dense_in_tol_units") is not None
            ]
            last_wrms: float | None = wrms_vals[-1] if wrms_vals else None
            max_wrms: float | None = max(wrms_vals) if wrms_vals else None
        else:
            comparable = False
            if p["preflight_status"] == "PREFLIGHT_TIMEOUT_INCOMPLETE":
                exclusion_reason = "PREFLIGHT_TIMEOUT_INCOMPLETE"
            elif all_7_ok and not dense_ok:
                exclusion_reason = "DENSE_REFERENCE_INCOMPLETE"
            else:
                exclusion_reason = str(p["terminal_state"])
            speedup_vs_dense = None
            last_wrms = None
            max_wrms = None

        row = {
            "n": n,
            "arm": arm_name,
            "threads": threads,
            "rayon_num_threads_env": p["rayon_num_threads_env"],
            "terminal_state": p["terminal_state"],
            "preflight_status": p["preflight_status"],
            "rotation_status": p["rotation_status"],
            "original_c5_outer_exit_would_be_zero": True,
            "reached_t_end": (
                bool(last_exec.get("reached_t_end", False))
                if last_exec is not None
                else False
            ),
            "solver_target_time_success": all_7_ok,
            "all_7_retained_complete_ok": all_7_ok,
            "warmups": WARMUP_REPS,
            "repetitions": p["retained_complete_ok_count"],
            "retained_reps_expected": RETAINED_REPS,
            "retained_reps_executed": p["retained_reps_executed"],
            "retained_complete_ok_count": p["retained_complete_ok_count"],
            "warmup_terminal_states": p["warmup_terminal_states"],
            "retained_terminal_states": p["retained_terminal_states"],
            "comparable_for_timing_ranking": comparable,
            "ranking_exclusion_reason": exclusion_reason,
            "median_seconds": arm_med,
            "median_wall_seconds": p["median_wall_seconds"],
            "min_retained_seconds": p["min_retained_seconds"],
            "max_retained_seconds": p["max_retained_seconds"],
            "retained_seconds": p["retained_seconds"],
            "speedup_vs_dense": speedup_vs_dense,
            "endpoint_wrms_diff_vs_dense_in_tol_units": last_wrms,
            "max_retained_endpoint_wrms_diff_vs_dense_in_tol_units": max_wrms,
            "last_rep_status": (
                last_exec.get("status") if last_exec is not None else None
            ),
            "last_rep_t_reached": (
                last_exec.get("t_reached") if last_exec is not None else None
            ),
            "last_rep_attempts": (
                last_exec.get("attempts") if last_exec is not None else None
            ),
            "last_rep_stagnation_t_plus_hh_eq_t": (
                last_exec.get("stagnation_t_plus_hh_eq_t")
                if last_exec is not None
                else None
            ),
            "startup": last_exec.get("startup") if last_exec is not None else None,
            "steps": last_exec.get("steps") if last_exec is not None else None,
            "stored_f64_model": 3 * n * n if arm_name == "dense" else 6 * 61 * n,
            "preflight": p["preflight"],
            "reps": p["reps"],
        }
        arm_rows.append(row)

    comparable_sorted = sorted(
        [r for r in arm_rows if r["comparable_for_timing_ranking"]],
        key=lambda r: float(r["median_seconds"]),
    )
    excluded_arms = [
        {
            "arm": r["arm"],
            "terminal_state": r["terminal_state"],
            "ranking_exclusion_reason": r["ranking_exclusion_reason"],
        }
        for r in arm_rows
        if not r["comparable_for_timing_ranking"]
    ]
    any_timeout_incomplete = any(
        r["terminal_state"] == "TIMEOUT_INCOMPLETE" for r in arm_rows
    )
    any_protocol_incomplete = dim_cap_exhausted or any(
        r["terminal_state"] == "PROTOCOL_INCOMPLETE" for r in arm_rows
    )
    all_6_arms_complete_ok = all(r["all_7_retained_complete_ok"] for r in arm_rows)
    protocol_complete = not any_protocol_incomplete and not any_timeout_incomplete

    dim_result: dict[str, Any] = {
        "schema": "vigilode.c5-sharded-dimension-result.v1",
        "n": n,
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "integration_cap_seconds": int_cap,
        "dimension_cap_seconds": dim_cap,
        "dimension_wall_seconds": round(dim_wall, 6),
        "preflight_enabled": do_preflight,
        "dimension_cap_exhausted": dim_cap_exhausted,
        "any_timeout_incomplete": any_timeout_incomplete,
        "protocol_complete": protocol_complete,
        "all_6_arms_complete_ok": all_6_arms_complete_ok,
        "dense_reference_complete_ok": dense_ok,
        "dense_ref_path": rel_or_abs(dense_ref_path) if dense_ref_path.is_file() else None,
        "comparable_ranking": [
            {
                "rank": idx + 1,
                "arm": r["arm"],
                "median_seconds": r["median_seconds"],
                "speedup_vs_dense": r["speedup_vs_dense"],
                "endpoint_wrms_diff_vs_dense_in_tol_units": r[
                    "endpoint_wrms_diff_vs_dense_in_tol_units"
                ],
            }
            for idx, r in enumerate(comparable_sorted)
        ],
        "fastest_complete_arm": (
            comparable_sorted[0]["arm"] if comparable_sorted else None
        ),
        "excluded_from_ranking": excluded_arms,
        "arms": arm_rows,
        "rotation_schedule_log": rotation_log,
    }

    dim_summary_path = raw_dir / f"n{n}_dimension_result.json"
    dim_summary_path.write_text(
        json.dumps(dim_result, indent=2) + "\n", encoding="utf-8"
    )
    return dim_result


def compact_row(arm_row: dict[str, Any]) -> dict[str, Any]:
    return {
        k: v
        for k, v in arm_row.items()
        if k not in ("reps", "preflight")
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Run Decision 3 sharded protocol for c5_measured_crossover_paired_interleaved."
    )
    parser.add_argument(
        "--dims",
        type=str,
        default="25,50,100,200,400,800",
        help="Comma-separated dimensions from {25,50,100,200,400,800}",
    )
    parser.add_argument(
        "--runner-bin",
        type=pathlib.Path,
        default=DEFAULT_RUNNER_BIN,
        help="Path to compiled measurement c5_profiled_sharded_runner binary",
    )
    parser.add_argument(
        "--progress-interval-ms",
        type=int,
        default=1000,
        help="Progress heartbeat interval passed to runner (default: 1000)",
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=DEFAULT_OUT,
        help="Output JSON path for C5_SHARDED_PROTOCOL_RESULT.json",
    )
    parser.add_argument(
        "--raw-dir",
        type=pathlib.Path,
        default=DEFAULT_RAW_DIR,
        help="Directory for per-dimension raw receipts",
    )
    parser.add_argument(
        "--log-dir",
        type=pathlib.Path,
        default=DEFAULT_LOG_DIR,
        help="Directory for stdout/stderr logs",
    )
    parser.add_argument(
        "--merge-existing",
        action="store_true",
        default=False,
        help="Merge previously saved raw/n<dim>_dimension_result.json for non-selected dims into --out",
    )
    args = parser.parse_args()

    try:
        requested_dims = [int(tok.strip()) for tok in args.dims.split(",") if tok.strip()]
    except ValueError as exc:
        print(f"ERROR: invalid --dims '{args.dims}': {exc}", file=sys.stderr)
        return 2
    if not requested_dims:
        print("ERROR: --dims cannot be empty", file=sys.stderr)
        return 2
    for d in requested_dims:
        if d not in DIM_CONFIGS:
            print(
                f"ERROR: unsupported dimension {d}; expected subset of {sorted(DIM_CONFIGS)}",
                file=sys.stderr,
            )
            return 2

    if not (args.runner_bin.is_file() and os.access(args.runner_bin, os.X_OK)):
        print(
            f"ERROR: runner binary missing or not executable: {args.runner_bin}",
            file=sys.stderr,
        )
        return 2

    runner_sha = sha256_file(args.runner_bin)
    args.raw_dir.mkdir(parents=True, exist_ok=True)
    args.log_dir.mkdir(parents=True, exist_ok=True)

    started_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    t0_all = time.monotonic()

    dim_results_by_n: dict[int, dict[str, Any]] = {}
    if args.merge_existing:
        for d in sorted(DIM_CONFIGS):
            existing_path = args.raw_dir / f"n{d}_dimension_result.json"
            if d not in requested_dims and existing_path.is_file():
                dim_results_by_n[d] = json.loads(
                    existing_path.read_text(encoding="utf-8")
                )

    for n in requested_dims:
        dim_results_by_n[n] = run_dimension(
            n=n,
            runner_bin=args.runner_bin,
            progress_interval_ms=args.progress_interval_ms,
            raw_dir=args.raw_dir,
            log_dir=args.log_dir,
        )

    total_wall = time.monotonic() - t0_all
    finished_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    ordered_dims = sorted(dim_results_by_n.keys())
    dimensions_payload = {str(d): dim_results_by_n[d] for d in ordered_dims}
    flat_rows = [
        compact_row(arm_row)
        for d in ordered_dims
        for arm_row in dim_results_by_n[d]["arms"]
    ]

    terminal_state_counts: dict[str, int] = {}
    for row in flat_rows:
        st = str(row["terminal_state"])
        terminal_state_counts[st] = terminal_state_counts.get(st, 0) + 1

    all_requested_protocol_complete = all(
        bool(dim_results_by_n[d]["protocol_complete"]) for d in ordered_dims
    )
    all_6_dims_present = ordered_dims == sorted(DIM_CONFIGS.keys())

    summary: dict[str, Any] = {
        "schema": "vigilode.c5-sharded-protocol-result.v1",
        "unit": "VIGILODE-REL-NEXT-20261206",
        "decision": "PROFILED_SHARDED_COVERAGE",
        "source_contract": "crates/rodas5p-integrators/tests/ppsw1_linear_backend_contracts.rs::c5_measured_crossover_paired_interleaved",
        "profile": "measurement",
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "total_wall_seconds": round(total_wall, 6),
        "runner_binary_path": str(args.runner_bin),
        "runner_binary_sha256": runner_sha,
        "legacy_test_file_modified": False,
        "unmodified_solver_semantics": True,
        "original_c5_outer_exit_would_be_zero_documented": True,
        "anti_conflation_ranking_enforced": True,
        "requested_dims": requested_dims,
        "included_dims": ordered_dims,
        "all_6_dims_present": all_6_dims_present,
        "all_included_dims_protocol_complete": all_requested_protocol_complete,
        "protocol_rules": {
            "total_reps_per_arm": TOTAL_REPS,
            "warmup_reps_discarded": WARMUP_REPS,
            "retained_reps_timed": RETAINED_REPS,
            "rotation_formula": "for rep in range(9): for k in range(6): a = (k + rep) % 6",
            "rayon_threads_policy": {
                name: ("6" if th == 6 else "1") for name, th in ARMS
            },
            "dimension_budgets": {str(k): v for k, v in DIM_CONFIGS.items()},
            "ranking_rule": (
                "median_seconds requires all 7 retained reps COMPLETE_OK; "
                "speedup_vs_dense and endpoint_wrms_diff_vs_dense_in_tol_units "
                "require BOTH dense and arm COMPLETE_OK across all 7 retained reps."
            ),
        },
        "terminal_state_counts": terminal_state_counts,
        "comparable_cells_count": sum(
            1 for r in flat_rows if r["comparable_for_timing_ranking"]
        ),
        "excluded_cells_count": sum(
            1 for r in flat_rows if not r["comparable_for_timing_ranking"]
        ),
        "rows": flat_rows,
        "dimensions": dimensions_payload,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "result_path": str(args.out),
                "included_dims": ordered_dims,
                "all_6_dims_present": all_6_dims_present,
                "all_included_dims_protocol_complete": all_requested_protocol_complete,
                "terminal_state_counts": terminal_state_counts,
                "comparable_cells_count": summary["comparable_cells_count"],
                "excluded_cells_count": summary["excluded_cells_count"],
                "total_wall_seconds": round(total_wall, 6),
            }
        ),
        flush=True,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
