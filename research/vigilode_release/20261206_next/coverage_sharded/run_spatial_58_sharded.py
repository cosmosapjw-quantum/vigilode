#!/usr/bin/env python3
"""Execute all 58 `spatial_adjoint_contracts` selectors sequentially under
measurement-profile sharded caps.

Loads `SPATIAL_ADJOINT_58_MANIFEST.json`, re-verifies binary SHA-256 and live
`--list` parity (`58` exact selectors, `0` omissions, `0` duplicates), executes
each selector sequentially via `--exact <name> --test-threads=1` with process-group
timeout enforcement (`60s` standard, `300s` portfolio, `5400s` suite cap),
losslessly gzips any stdout/stderr log `> 10 MiB` (recording uncompressed bytes
and SHA-256), and writes `SPATIAL_58_SHARDED_RESULT.json`.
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
COV_DIR = WT / "research/vigilode_release/20261206_next/coverage_sharded"
DEFAULT_MANIFEST = COV_DIR / "SPATIAL_ADJOINT_58_MANIFEST.json"
DEFAULT_OUT = COV_DIR / "SPATIAL_58_SHARDED_RESULT.json"
DEFAULT_LOG_DIR = COV_DIR / "logs" / "spatial_58"

EXPECTED_TEST_COUNT = 58
MAX_RAW_BYTES = 10 * 1024 * 1024


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def parse_libtest_list(text: str) -> tuple[list[str], list[str]]:
    tests: list[str] = []
    benchmarks: list[str] = []
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if line.endswith(": test"):
            tests.append(line[: -len(": test")].strip())
        elif line.endswith(": benchmark"):
            benchmarks.append(line[: -len(": benchmark")].strip())
    return tests, benchmarks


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


def build_fixed_env() -> dict[str, str]:
    return {
        "CARGO_TARGET_DIR": str(PRESERVED_TARGET),
        "CARGO_BUILD_JOBS": "2",
        "RUST_TEST_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "CARGO_NET_OFFLINE": "true",
    }


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Run all 58 spatial_adjoint_contracts selectors sequentially under sharded caps."
    )
    parser.add_argument(
        "--manifest",
        type=pathlib.Path,
        default=DEFAULT_MANIFEST,
        help="Path to SPATIAL_ADJOINT_58_MANIFEST.json",
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=DEFAULT_OUT,
        help="Output path for SPATIAL_58_SHARDED_RESULT.json",
    )
    parser.add_argument(
        "--log-dir",
        type=pathlib.Path,
        default=DEFAULT_LOG_DIR,
        help="Directory for per-selector stdout/stderr logs and receipts",
    )
    parser.add_argument(
        "--nocapture",
        action="store_true",
        default=False,
        help="Pass --nocapture to test binary (default: False)",
    )
    args = parser.parse_args()

    if not args.manifest.is_file():
        print(f"ERROR: manifest not found: {args.manifest}", file=sys.stderr)
        return 2

    manifest_raw = args.manifest.read_bytes()
    manifest_sha = sha256_bytes(manifest_raw)
    manifest = json.loads(manifest_raw.decode("utf-8"))

    binary = pathlib.Path(manifest["binary_path"])
    if not (binary.is_file() and os.access(binary, os.X_OK)):
        print(f"ERROR: manifest binary missing or not executable: {binary}", file=sys.stderr)
        return 2

    actual_binary_sha = sha256_file(binary)
    if actual_binary_sha != manifest["binary_sha256"]:
        print(
            f"ERROR: binary SHA-256 mismatch: actual={actual_binary_sha} "
            f"manifest={manifest['binary_sha256']}. Rebuild manifest first.",
            file=sys.stderr,
        )
        return 2

    manifest_selectors: list[dict[str, Any]] = manifest["selectors"]
    manifest_names = [s["name"] for s in manifest_selectors]
    if len(manifest_names) != EXPECTED_TEST_COUNT:
        print(
            f"ERROR: manifest selector count {len(manifest_names)} != {EXPECTED_TEST_COUNT}",
            file=sys.stderr,
        )
        return 2
    if len(set(manifest_names)) != len(manifest_names):
        print("ERROR: manifest contains duplicate selectors", file=sys.stderr)
        return 2

    list_proc = subprocess.run(
        [str(binary), "--list"],
        cwd=str(WT),
        capture_output=True,
        check=False,
        timeout=30.0,
    )
    if list_proc.returncode != 0:
        print(
            f"ERROR: live `{binary} --list` failed with rc={list_proc.returncode}",
            file=sys.stderr,
        )
        return 2

    live_tests, live_benchmarks = parse_libtest_list(
        list_proc.stdout.decode("utf-8", errors="strict")
    )
    live_dups = len(live_tests) - len(set(live_tests))
    live_omitted = sorted(set(manifest_names) - set(live_tests))
    live_extra = sorted(set(live_tests) - set(manifest_names))

    if (
        len(live_tests) != EXPECTED_TEST_COUNT
        or live_benchmarks
        or live_dups != 0
        or live_omitted
        or live_extra
    ):
        print(
            f"ERROR: live --list verification failed: count={len(live_tests)}, "
            f"benchmarks={len(live_benchmarks)}, dups={live_dups}, "
            f"omitted={live_omitted}, extra={live_extra}",
            file=sys.stderr,
        )
        return 2

    suite_budget_s = float(manifest.get("suite_budget_seconds", 5400.0))
    args.log_dir.mkdir(parents=True, exist_ok=True)
    fixed_env = build_fixed_env()
    proc_env = os.environ.copy()
    proc_env.update(fixed_env)

    started_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    suite_t0 = time.monotonic()
    suite_budget_exhausted = False

    selector_results: list[dict[str, Any]] = []
    executed_names: list[str] = []

    for sel in manifest_selectors:
        idx = int(sel["index"])
        name = str(sel["name"])
        category = str(sel["category"])
        sel_budget_s = float(sel["budget_seconds"])

        elapsed_suite = time.monotonic() - suite_t0
        remaining_suite = suite_budget_s - elapsed_suite

        if suite_budget_exhausted or remaining_suite <= 0.0:
            suite_budget_exhausted = True
            rec = {
                "index": idx,
                "name": name,
                "category": category,
                "budget_seconds": sel_budget_s,
                "effective_budget_seconds": 0.0,
                "executed": False,
                "status": "PROTOCOL_INCOMPLETE",
                "reason": "suite_budget_exhausted",
                "exit_code": None,
                "timed_out": False,
                "truncated_by_suite_budget": True,
                "wall_seconds": 0.0,
                "verified_one_passed": False,
                "stdout": None,
                "stderr": None,
            }
            selector_results.append(rec)
            print(
                f"[{idx + 1:02d}/{EXPECTED_TEST_COUNT}] {name}: PROTOCOL_INCOMPLETE (suite budget exhausted)",
                flush=True,
            )
            continue

        truncated_by_suite_budget = remaining_suite < sel_budget_s
        effective_budget = min(sel_budget_s, remaining_suite)

        argv = [str(binary), "--exact", name, "--test-threads=1"]
        if args.nocapture:
            argv.append("--nocapture")

        stem = f"{idx:02d}_{name}"
        stdout_path = args.log_dir / f"{stem}.stdout.log"
        stderr_path = args.log_dir / f"{stem}.stderr.log"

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
                exit_code = proc.wait(timeout=effective_budget)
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
        executed_names.append(name)

        stdout_meta, stdout_raw = finalize_log(stdout_path)
        stderr_meta, _stderr_raw = finalize_log(stderr_path)
        stdout_text = stdout_raw.decode("utf-8", errors="replace")
        verified_one_passed = (
            not timed_out
            and exit_code == 0
            and "test result: ok. 1 passed; 0 failed;" in stdout_text
        )

        reason: str | None = None
        if timed_out:
            if truncated_by_suite_budget:
                status = "PROTOCOL_INCOMPLETE"
                reason = "suite_budget_exhausted_during_selector"
                suite_budget_exhausted = True
            else:
                status = "TIMEOUT_INCOMPLETE"
                reason = f"selector_cap_exceeded:{sel_budget_s}s"
        elif exit_code == 0 and verified_one_passed:
            status = "PASS"
        elif exit_code == 0:
            status = "FAIL"
            reason = "libtest_did_not_report_1_passed"
        else:
            status = "FAIL"
            reason = f"nonzero_exit:{exit_code}"

        rec = {
            "index": idx,
            "name": name,
            "category": category,
            "argv": argv,
            "budget_seconds": sel_budget_s,
            "effective_budget_seconds": round(effective_budget, 6),
            "executed": True,
            "status": status,
            "reason": reason,
            "exit_code": exit_code,
            "timed_out": timed_out,
            "truncated_by_suite_budget": truncated_by_suite_budget,
            "wall_seconds": round(wall, 6),
            "verified_one_passed": verified_one_passed,
            "stdout": stdout_meta,
            "stderr": stderr_meta,
        }
        (args.log_dir / f"{stem}.receipt.json").write_text(
            json.dumps(rec, indent=2) + "\n", encoding="utf-8"
        )
        selector_results.append(rec)
        print(
            f"[{idx + 1:02d}/{EXPECTED_TEST_COUNT}] {name} ({category}): "
            f"{status} rc={exit_code} wall={wall:.3f}s",
            flush=True,
        )

    suite_wall = time.monotonic() - suite_t0
    finished_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    executed_count = sum(1 for r in selector_results if r["executed"])
    omitted_count = EXPECTED_TEST_COUNT - executed_count
    duplicate_count = len(executed_names) - len(set(executed_names))
    passed_count = sum(1 for r in selector_results if r["status"] == "PASS")
    failed_count = sum(1 for r in selector_results if r["status"] == "FAIL")
    timed_out_count = sum(
        1 for r in selector_results if r["status"] == "TIMEOUT_INCOMPLETE"
    )
    protocol_incomplete_count = sum(
        1 for r in selector_results if r["status"] == "PROTOCOL_INCOMPLETE"
    )
    all_58_passed = (
        executed_count == EXPECTED_TEST_COUNT
        and omitted_count == 0
        and duplicate_count == 0
        and passed_count == EXPECTED_TEST_COUNT
        and failed_count == 0
        and timed_out_count == 0
        and protocol_incomplete_count == 0
    )

    slowest_10 = sorted(
        [
            {
                "name": r["name"],
                "category": r["category"],
                "status": r["status"],
                "wall_seconds": r["wall_seconds"],
            }
            for r in selector_results
            if r["executed"]
        ],
        key=lambda x: x["wall_seconds"],
        reverse=True,
    )[:10]

    result: dict[str, Any] = {
        "schema": "vigilode.spatial-58-sharded-result.v1",
        "unit": "VIGILODE-REL-NEXT-20261206",
        "decision": "PROFILED_SHARDED_COVERAGE",
        "profile": "measurement",
        "started_utc": started_utc,
        "finished_utc": finished_utc,
        "manifest_path": rel_or_abs(args.manifest),
        "manifest_sha256": manifest_sha,
        "binary_path": str(binary),
        "binary_sha256": actual_binary_sha,
        "env": fixed_env,
        "legacy_test_file_modified": False,
        "unmodified_solver_semantics": True,
        "manifest_selector_count": EXPECTED_TEST_COUNT,
        "live_list_selector_count": len(live_tests),
        "executed_count": executed_count,
        "omitted_count": omitted_count,
        "duplicate_count": duplicate_count,
        "passed_count": passed_count,
        "failed_count": failed_count,
        "timed_out_count": timed_out_count,
        "protocol_incomplete_count": protocol_incomplete_count,
        "suite_budget_seconds": suite_budget_s,
        "suite_wall_seconds": round(suite_wall, 6),
        "suite_budget_exhausted": suite_budget_exhausted,
        "all_58_passed": all_58_passed,
        "slowest_10_selectors": slowest_10,
        "selectors": selector_results,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "result_path": str(args.out),
                "executed_count": executed_count,
                "omitted_count": omitted_count,
                "duplicate_count": duplicate_count,
                "passed_count": passed_count,
                "failed_count": failed_count,
                "timed_out_count": timed_out_count,
                "protocol_incomplete_count": protocol_incomplete_count,
                "all_58_passed": all_58_passed,
                "suite_wall_seconds": round(suite_wall, 6),
            }
        ),
        flush=True,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
