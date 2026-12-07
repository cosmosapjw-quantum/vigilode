#!/usr/bin/env python3
"""Build the frozen 58-selector measurement manifest for `spatial_adjoint_contracts`.

Reads the live `--list` output from the already-compiled `--profile measurement`
`spatial_adjoint_contracts-*` test binary, asserts exact parity with the historical
58-test reference list (`0` omissions, `0` duplicates, `0` unexpected extras),
classifies each selector into `portfolio` (`300s` cap) or `standard` (`60s` cap)
under a `5400s` (`90m`) suite budget, records the binary SHA-256, and writes
`SPATIAL_ADJOINT_58_MANIFEST.json`.
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import pathlib
import subprocess
import sys
from typing import Any

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-next-20261206")
PRESERVED_TARGET = pathlib.Path(
    "/home/cosmosapjw/vigilode-preserved/20261206-release-next/target"
)
DEFAULT_REF_LIST = (
    WT
    / "research/vigilode_release/20261206_blockers/coverage_and_provenance/logs/SPATIAL_TEST_LIST.stdout.log"
)
DEFAULT_OUT = (
    WT
    / "research/vigilode_release/20261206_next/coverage_sharded/SPATIAL_ADJOINT_58_MANIFEST.json"
)

EXPECTED_TEST_COUNT = 58
STANDARD_BUDGET_SECONDS = 60.0
PORTFOLIO_BUDGET_SECONDS = 300.0
SUITE_BUDGET_SECONDS = 5400.0


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def find_measurement_spatial_binary(
    target_dir: pathlib.Path,
) -> tuple[pathlib.Path, list[pathlib.Path]]:
    deps_dir = target_dir / "measurement" / "deps"
    if not deps_dir.is_dir():
        raise FileNotFoundError(
            f"measurement deps directory does not exist: {deps_dir}"
        )
    cands = sorted(
        [
            p
            for p in deps_dir.glob("spatial_adjoint_contracts-*")
            if p.is_file()
            and os.access(p, os.X_OK)
            and not p.name.endswith(".d")
            and not p.name.endswith(".rmeta")
        ],
        key=lambda p: (p.stat().st_mtime_ns, p.name),
        reverse=True,
    )
    if not cands:
        raise FileNotFoundError(
            f"no executable spatial_adjoint_contracts-* binary found in {deps_dir}"
        )
    return cands[0], cands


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


def classify_selector(name: str) -> tuple[str, float]:
    if "portfolio" in name:
        return "portfolio", PORTFOLIO_BUDGET_SECONDS
    return "standard", STANDARD_BUDGET_SECONDS


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build SPATIAL_ADJOINT_58_MANIFEST.json from measurement test binary."
    )
    parser.add_argument(
        "--target-dir",
        type=pathlib.Path,
        default=PRESERVED_TARGET,
        help="Preserved Cargo target dir containing measurement/deps/spatial_adjoint_contracts-*",
    )
    parser.add_argument(
        "--binary",
        type=pathlib.Path,
        default=None,
        help="Explicit path to compiled measurement spatial_adjoint_contracts test binary",
    )
    parser.add_argument(
        "--reference-list",
        type=pathlib.Path,
        default=DEFAULT_REF_LIST,
        help="Reference SPATIAL_TEST_LIST.stdout.log from blockers evidence",
    )
    parser.add_argument(
        "--out",
        type=pathlib.Path,
        default=DEFAULT_OUT,
        help="Output manifest JSON path",
    )
    args = parser.parse_args()

    if args.binary is not None:
        binary = args.binary.resolve()
        if not (binary.is_file() and os.access(binary, os.X_OK)):
            print(
                f"ERROR: explicit --binary is not an executable file: {binary}",
                file=sys.stderr,
            )
            return 2
        candidates = [binary]
    else:
        try:
            binary, candidates = find_measurement_spatial_binary(args.target_dir)
        except FileNotFoundError as exc:
            print(f"ERROR: {exc}", file=sys.stderr)
            return 2

    if not args.reference_list.is_file():
        print(
            f"ERROR: reference test list missing: {args.reference_list}",
            file=sys.stderr,
        )
        return 2

    ref_raw = args.reference_list.read_bytes()
    ref_sha = sha256_bytes(ref_raw)
    ref_tests, ref_benchmarks = parse_libtest_list(
        ref_raw.decode("utf-8", errors="strict")
    )

    if len(ref_tests) != EXPECTED_TEST_COUNT:
        print(
            f"ERROR: reference list has {len(ref_tests)} tests, expected {EXPECTED_TEST_COUNT}",
            file=sys.stderr,
        )
        return 2
    if len(set(ref_tests)) != len(ref_tests):
        print("ERROR: reference list contains duplicate test names", file=sys.stderr)
        return 2

    proc = subprocess.run(
        [str(binary), "--list"],
        cwd=str(WT),
        capture_output=True,
        check=False,
        timeout=30.0,
    )
    if proc.returncode != 0:
        print(
            f"ERROR: `{binary} --list` exited with {proc.returncode}: "
            f"{proc.stderr.decode('utf-8', errors='replace')}",
            file=sys.stderr,
        )
        return 2

    live_raw = proc.stdout
    live_sha = sha256_bytes(live_raw)
    live_tests, live_benchmarks = parse_libtest_list(
        live_raw.decode("utf-8", errors="strict")
    )

    duplicate_count = len(live_tests) - len(set(live_tests))
    omitted_vs_ref = sorted(set(ref_tests) - set(live_tests))
    extra_vs_ref = sorted(set(live_tests) - set(ref_tests))

    errors: list[str] = []
    if len(live_tests) != EXPECTED_TEST_COUNT:
        errors.append(
            f"live test count {len(live_tests)} != expected {EXPECTED_TEST_COUNT}"
        )
    if live_benchmarks or ref_benchmarks:
        errors.append(
            f"unexpected benchmarks found (live={len(live_benchmarks)}, ref={len(ref_benchmarks)})"
        )
    if duplicate_count != 0:
        errors.append(f"live --list has {duplicate_count} duplicate selector(s)")
    if omitted_vs_ref:
        errors.append(
            f"live --list omitted {len(omitted_vs_ref)} selector(s) vs reference: {omitted_vs_ref}"
        )
    if extra_vs_ref:
        errors.append(
            f"live --list has {len(extra_vs_ref)} extra selector(s) vs reference: {extra_vs_ref}"
        )

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 2

    binary_sha = sha256_file(binary)
    selectors: list[dict[str, Any]] = []
    portfolio_count = 0
    standard_count = 0
    for idx, name in enumerate(live_tests):
        category, budget_s = classify_selector(name)
        if category == "portfolio":
            portfolio_count += 1
        else:
            standard_count += 1
        selectors.append(
            {
                "index": idx,
                "name": name,
                "category": category,
                "budget_seconds": budget_s,
            }
        )

    manifest: dict[str, Any] = {
        "schema": "vigilode.spatial-adjoint-58-manifest.v1",
        "unit": "VIGILODE-REL-NEXT-20261206",
        "decision": "PROFILED_SHARDED_COVERAGE",
        "generated_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "profile": "measurement",
        "binary_path": str(binary),
        "binary_name": binary.name,
        "binary_size_bytes": binary.stat().st_size,
        "binary_sha256": binary_sha,
        "candidate_binaries_count": len(candidates),
        "reference_list_path": str(args.reference_list),
        "reference_list_sha256": ref_sha,
        "live_list_stdout_sha256": live_sha,
        "expected_test_count": EXPECTED_TEST_COUNT,
        "live_test_count": len(live_tests),
        "duplicate_count": duplicate_count,
        "omitted_vs_reference_count": len(omitted_vs_ref),
        "extra_vs_reference_count": len(extra_vs_ref),
        "portfolio_count": portfolio_count,
        "standard_count": standard_count,
        "suite_budget_seconds": SUITE_BUDGET_SECONDS,
        "standard_selector_budget_seconds": STANDARD_BUDGET_SECONDS,
        "portfolio_selector_budget_seconds": PORTFOLIO_BUDGET_SECONDS,
        "selectors": selectors,
    }

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(
        json.dumps(
            {
                "manifest_path": str(args.out),
                "binary_path": str(binary),
                "binary_sha256": binary_sha,
                "live_test_count": len(live_tests),
                "portfolio_count": portfolio_count,
                "standard_count": standard_count,
                "suite_budget_seconds": SUITE_BUDGET_SECONDS,
            }
        ),
        flush=True,
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
