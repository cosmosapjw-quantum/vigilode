#!/usr/bin/env python3
"""Profiled, sharded runner for all 58 selectors of `vigilode::spatial_adjoint_contracts`.

Executes every selector in `SPATIAL_58_MANIFEST.json` strictly serially under the
`measurement` profile with OS process-group timeouts, suite-wide budget enforcement,
fail-closed `--list --format terse` bijection verification, host loadavg/process
snapshots, and lossless gzipping for any stdout/stderr log > 5 MiB.
"""

from __future__ import annotations

import argparse
import datetime
import gzip
import hashlib
import json
import os
import pathlib
import re
import signal
import subprocess
import sys
import time
from typing import Any

DEFAULT_LOG_DIR = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/logs/spatial_58"
)
DEFAULT_MANIFEST = pathlib.Path(__file__).resolve().parent / "SPATIAL_58_MANIFEST.json"
GZIP_THRESHOLD_BYTES = 5 * 1024 * 1024
SIGTERM_GRACE_SECONDS = 5.0
LIST_TIMEOUT_SECONDS = 30.0
SUMMARY_LINE_RE = re.compile(r"^\d+\s+tests?,\s+\d+\s+benchmarks?$")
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


def finalize_log_file(path: pathlib.Path) -> tuple[bytes, dict[str, Any]]:
    raw = path.read_bytes()
    raw_len = len(raw)
    raw_sha = sha256_bytes(raw)
    if raw_len > GZIP_THRESHOLD_BYTES:
        gz_path = path.with_suffix(path.suffix + ".gz")
        with gzip.open(gz_path, "wb", compresslevel=6) as gz:
            gz.write(raw)
        path.unlink()
        meta: dict[str, Any] = {
            "path": str(gz_path),
            "compressed": True,
            "uncompressed_bytes": raw_len,
            "uncompressed_sha256": raw_sha,
            "compressed_bytes": gz_path.stat().st_size,
        }
        return raw, meta
    meta = {
        "path": str(path),
        "compressed": False,
        "uncompressed_bytes": raw_len,
        "uncompressed_sha256": raw_sha,
    }
    return raw, meta


def run_process_group(
    argv: list[str],
    timeout_sec: float,
    stdout_path: pathlib.Path,
    stderr_path: pathlib.Path,
    env: dict[str, str],
) -> tuple[int, bool, float, bool]:
    """Run argv in its own OS process group; returns (exit_code, timed_out, wall_s, sigkill_used)."""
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
            exit_code = proc.wait(timeout=timeout_sec)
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


def parse_libtest_terse_list(stdout_text: str) -> tuple[list[str], list[str]]:
    tests: list[str] = []
    unexpected: list[str] = []
    for raw_line in stdout_text.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if SUMMARY_LINE_RE.fullmatch(line):
            continue
        if line.endswith(": test"):
            tests.append(line[: -len(": test")].strip())
        else:
            unexpected.append(line)
    return tests, unexpected


def find_duplicates(items: list[str]) -> list[str]:
    seen: set[str] = set()
    dups: set[str] = set()
    for item in items:
        if item in seen:
            dups.add(item)
        seen.add(item)
    return sorted(dups)


def write_json(path: pathlib.Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--binary",
        required=True,
        type=pathlib.Path,
        help="Path to compiled measurement-profile spatial_adjoint_contracts binary.",
    )
    parser.add_argument(
        "--out",
        required=True,
        type=pathlib.Path,
        help="Output JSON path (e.g. SPATIAL_58_SHARDED_RESULT.json).",
    )
    parser.add_argument(
        "--log-dir",
        type=pathlib.Path,
        default=DEFAULT_LOG_DIR,
        help="Directory to write per-selector stdout/stderr logs.",
    )
    parser.add_argument(
        "--manifest",
        type=pathlib.Path,
        default=DEFAULT_MANIFEST,
        help="Path to SPATIAL_58_MANIFEST.json.",
    )
    parser.add_argument(
        "--suite-budget-sec",
        type=float,
        default=None,
        help="Optional override for suite budget seconds (defaults to manifest value 5400.0).",
    )
    args = parser.parse_args()

    binary = args.binary.resolve()
    out_path = args.out.resolve()
    log_dir = args.log_dir.resolve()
    manifest_path = args.manifest.resolve()

    assert_safe_output_path(out_path, "--out")
    assert_safe_output_path(log_dir, "--log-dir")

    if not binary.is_file() or not os.access(binary, os.X_OK):
        print(f"ERROR: binary missing or not executable: {binary}", file=sys.stderr)
        return 2
    if not manifest_path.is_file():
        print(f"ERROR: manifest missing: {manifest_path}", file=sys.stderr)
        return 2

    log_dir.mkdir(parents=True, exist_ok=True)
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest_selectors: list[dict[str, Any]] = manifest["selectors"]
    manifest_names = [entry["name"] for entry in manifest_selectors]
    manifest_dups = find_duplicates(manifest_names)
    suite_budget_sec = (
        float(args.suite_budget_sec)
        if args.suite_budget_sec is not None
        else float(manifest["suite_budget_seconds"])
    )
    if suite_budget_sec <= 0.0:
        print("ERROR: --suite-budget-sec must be > 0", file=sys.stderr)
        return 2

    bin_bytes, bin_sha = sha256_file(binary)
    manifest_bytes, manifest_sha = sha256_file(manifest_path)
    env = controlled_env()

    # Step 1: Fail-closed `--list --format terse` bijection check
    list_stdout_path = log_dir / "00_list_terse.stdout.log"
    list_stderr_path = log_dir / "00_list_terse.stderr.log"
    list_argv = [str(binary), "--list", "--format", "terse"]
    list_rc, list_timed_out, list_wall, list_sigkill = run_process_group(
        list_argv,
        LIST_TIMEOUT_SECONDS,
        list_stdout_path,
        list_stderr_path,
        env,
    )
    list_stdout_raw, list_stdout_meta = finalize_log_file(list_stdout_path)
    _, list_stderr_meta = finalize_log_file(list_stderr_path)
    binary_names, unexpected_list_lines = parse_libtest_terse_list(
        list_stdout_raw.decode("utf-8", errors="replace")
    )
    binary_dups = find_duplicates(binary_names)

    manifest_set = set(manifest_names)
    binary_set = set(binary_names)
    missing_in_binary = sorted(manifest_set - binary_set)
    extra_in_binary = sorted(binary_set - manifest_set)
    bijection_ok = (
        list_rc == 0
        and not list_timed_out
        and len(manifest_names) == int(manifest["total_selectors"])
        and len(manifest_dups) == 0
        and len(binary_dups) == 0
        and len(missing_in_binary) == 0
        and len(extra_in_binary) == 0
        and len(unexpected_list_lines) == 0
    )

    bijection_report = {
        "bijection_ok": bijection_ok,
        "list_argv": list_argv,
        "list_exit_code": list_rc,
        "list_timed_out": list_timed_out,
        "list_sigkill_used": list_sigkill,
        "list_wall_seconds": round(list_wall, 6),
        "manifest_selector_count": len(manifest_names),
        "binary_selector_count": len(binary_names),
        "manifest_duplicates": manifest_dups,
        "binary_duplicates": binary_dups,
        "missing_in_binary": missing_in_binary,
        "extra_in_binary": extra_in_binary,
        "unexpected_list_lines": unexpected_list_lines,
        "stdout": list_stdout_meta,
        "stderr": list_stderr_meta,
    }

    if not bijection_ok:
        failure_payload = {
            "schema": "vigilode.spatial-58-sharded-result.v1",
            "unit": "VIGILODE-OWNER-DECISIONS-20261206",
            "date_kst": "2026-12-06",
            "recorded_utc": utc_now_iso(),
            "status": "MANIFEST_BIJECTION_FAILED",
            "all_58_passed": False,
            "binary": {"path": str(binary), "bytes": bin_bytes, "sha256": bin_sha},
            "manifest": {"path": str(manifest_path), "bytes": manifest_bytes, "sha256": manifest_sha},
            "bijection_check": bijection_report,
            "results": [],
        }
        write_json(out_path, failure_payload)
        print(
            f"FAIL CLOSED: manifest bijection mismatch! "
            f"missing={missing_in_binary} extra={extra_in_binary} "
            f"manifest_dups={manifest_dups} binary_dups={binary_dups} "
            f"unexpected={unexpected_list_lines} list_rc={list_rc}",
            file=sys.stderr,
        )
        return 2

    # Step 2: Host snapshot before execution
    host_before = capture_host_snapshot()
    suite_started_utc = utc_now_iso()
    suite_t0 = time.monotonic()
    suite_budget_exhausted = False
    results: list[dict[str, Any]] = []

    ordered_selectors = sorted(manifest_selectors, key=lambda s: int(s["order_index"]))

    for sel in ordered_selectors:
        order_index = int(sel["order_index"])
        name = str(sel["name"])
        category = str(sel["category"])
        selector_timeout = float(sel["timeout_seconds"])

        elapsed_before = time.monotonic() - suite_t0
        remaining_budget = suite_budget_sec - elapsed_before

        if suite_budget_exhausted or remaining_budget <= 0.0:
            suite_budget_exhausted = True
            results.append(
                {
                    "order_index": order_index,
                    "name": name,
                    "category": category,
                    "selector_timeout_seconds": selector_timeout,
                    "effective_timeout_seconds": 0.0,
                    "started": False,
                    "status": "PROTOCOL_INCOMPLETE",
                    "reason": "suite_budget_exhausted_before_start",
                    "exit_code": None,
                    "timed_out": False,
                    "timeout_cause": None,
                    "sigkill_used": False,
                    "wall_seconds": 0.0,
                    "stdout_has_test_ok": False,
                    "stdout_has_1_passed_0_failed": False,
                    "stdout": None,
                    "stderr": None,
                }
            )
            print(
                f"[{order_index:02d}/57] {name} ({category}): PROTOCOL_INCOMPLETE (suite budget exhausted)",
                flush=True,
            )
            continue

        effective_timeout = min(selector_timeout, remaining_budget)
        capped_by_suite_budget = remaining_budget < selector_timeout
        argv = [str(binary), "--exact", name, "--test-threads=1"]
        stdout_path = log_dir / f"{order_index:02d}_{name}.stdout.log"
        stderr_path = log_dir / f"{order_index:02d}_{name}.stderr.log"

        exit_code, timed_out, wall, sigkill_used = run_process_group(
            argv,
            effective_timeout,
            stdout_path,
            stderr_path,
            env,
        )
        stdout_raw, stdout_meta = finalize_log_file(stdout_path)
        _, stderr_meta = finalize_log_file(stderr_path)

        stdout_text = stdout_raw.decode("utf-8", errors="replace")
        has_test_ok = f"test {name} ... ok" in stdout_text
        has_1_passed_0_failed = "1 passed; 0 failed" in stdout_text

        timeout_cause: str | None = None
        reason: str | None = None
        if timed_out:
            if capped_by_suite_budget or (time.monotonic() - suite_t0) >= suite_budget_sec:
                timeout_cause = "suite_budget_exhausted"
                suite_budget_exhausted = True
            else:
                timeout_cause = "per_test_timeout"
            selector_status = "TIMEOUT"
            reason = f"{timeout_cause} (effective_timeout={effective_timeout:.3f}s)"
        elif exit_code == 0 and has_test_ok and has_1_passed_0_failed:
            selector_status = "PASS"
        else:
            selector_status = "FAIL"
            reason = (
                f"exit_code={exit_code}, has_test_ok={has_test_ok}, "
                f"has_1_passed_0_failed={has_1_passed_0_failed}"
            )

        results.append(
            {
                "order_index": order_index,
                "name": name,
                "category": category,
                "selector_timeout_seconds": selector_timeout,
                "effective_timeout_seconds": round(effective_timeout, 6),
                "started": True,
                "status": selector_status,
                "reason": reason,
                "argv": argv,
                "exit_code": exit_code,
                "timed_out": timed_out,
                "timeout_cause": timeout_cause,
                "sigkill_used": sigkill_used,
                "wall_seconds": round(wall, 6),
                "stdout_has_test_ok": has_test_ok,
                "stdout_has_1_passed_0_failed": has_1_passed_0_failed,
                "stdout": stdout_meta,
                "stderr": stderr_meta,
            }
        )
        print(
            f"[{order_index:02d}/57] {name} ({category}): {selector_status} "
            f"rc={exit_code} wall={wall:.3f}s stdout_bytes={stdout_meta['uncompressed_bytes']}",
            flush=True,
        )

    total_suite_wall = time.monotonic() - suite_t0
    suite_finished_utc = utc_now_iso()
    host_after = capture_host_snapshot()

    passed_count = sum(1 for r in results if r["status"] == "PASS")
    failed_count = sum(1 for r in results if r["status"] == "FAIL")
    timed_out_count = sum(1 for r in results if r["status"] == "TIMEOUT")
    protocol_incomplete_count = sum(1 for r in results if r["status"] == "PROTOCOL_INCOMPLETE")

    all_58_passed = (
        len(results) == 58
        and passed_count == 58
        and failed_count == 0
        and timed_out_count == 0
        and protocol_incomplete_count == 0
        and not suite_budget_exhausted
    )

    if suite_budget_exhausted or protocol_incomplete_count > 0 or (
        timed_out_count > 0 and failed_count == 0
    ):
        overall_status = "INCOMPLETE"
    elif all_58_passed:
        overall_status = "PASS_58_OF_58_MEASUREMENT_SHARDED"
    elif failed_count > 0 and timed_out_count > 0:
        overall_status = "FAIL_AND_TIMEOUT"
    else:
        overall_status = "FAIL"

    portfolio_wall_sum = sum(r["wall_seconds"] for r in results if r["category"] == "portfolio")
    standard_wall_sum = sum(r["wall_seconds"] for r in results if r["category"] == "standard")
    top10_slowest = sorted(results, key=lambda r: r["wall_seconds"], reverse=True)[:10]

    payload = {
        "schema": "vigilode.spatial-58-sharded-result.v1",
        "unit": "VIGILODE-OWNER-DECISIONS-20261206",
        "date_kst": "2026-12-06",
        "profile": manifest["profile"],
        "binary_target": manifest["binary_target"],
        "suite_started_utc": suite_started_utc,
        "suite_finished_utc": suite_finished_utc,
        "status": overall_status,
        "all_58_passed": all_58_passed,
        "suite_budget_seconds": suite_budget_sec,
        "suite_budget_exhausted": suite_budget_exhausted,
        "total_suite_wall_seconds": round(total_suite_wall, 6),
        "sum_selector_wall_seconds": round(sum(r["wall_seconds"] for r in results), 6),
        "portfolio_wall_seconds_sum": round(portfolio_wall_sum, 6),
        "standard_wall_seconds_sum": round(standard_wall_sum, 6),
        "counts": {
            "total": len(results),
            "passed": passed_count,
            "failed": failed_count,
            "timed_out": timed_out_count,
            "protocol_incomplete": protocol_incomplete_count,
        },
        "env_controls": {
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "CARGO_NET_OFFLINE": "true",
            "nocapture": False,
            "gzip_threshold_bytes": GZIP_THRESHOLD_BYTES,
            "sigterm_grace_seconds": SIGTERM_GRACE_SECONDS,
        },
        "binary": {"path": str(binary), "bytes": bin_bytes, "sha256": bin_sha},
        "manifest": {"path": str(manifest_path), "bytes": manifest_bytes, "sha256": manifest_sha},
        "log_dir": str(log_dir),
        "bijection_check": bijection_report,
        "host_before": host_before,
        "host_after": host_after,
        "top10_slowest": [
            {
                "order_index": r["order_index"],
                "name": r["name"],
                "category": r["category"],
                "status": r["status"],
                "wall_seconds": r["wall_seconds"],
            }
            for r in top10_slowest
        ],
        "results": results,
    }
    write_json(out_path, payload)
    print(
        f"SPATIAL_58_SUMMARY status={overall_status} "
        f"passed={passed_count}/58 failed={failed_count} "
        f"timed_out={timed_out_count} incomplete={protocol_incomplete_count} "
        f"wall={total_suite_wall:.3f}s out={out_path}",
        flush=True,
    )
    return 0 if all_58_passed else 1


if __name__ == "__main__":
    sys.exit(main())
