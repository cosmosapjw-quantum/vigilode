#!/usr/bin/env python3
"""Single-command unit-discipline test runner with official expected-red labels (RL-N14).

Runs `rodas5p-krylov`, `vigilode`, and `rodas5p-integrators` with:
  CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1
  cargo test --locked -p <crate> --release --no-fail-fast

Exits 0 iff the failing tests across all three suites match the exact official
expected-red set:
  - ppsw1_6b_contracts::g3_protected_sources_are_byte_identical
      [HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206]
  - ptsw2b_contracts::h2_protected_sources_are_byte_identical
      [HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206]
  - mol_cartesian_contracts (c1_*), mol_reaction_contracts (c7_*),
    mol_sphere_contracts (c2_*)
      [MOL_R1_OPEN (mol_r1_closed_by_epoch_v2 = false)]
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
DEFAULT_OUT = ROOT / "research/referee_exec_20261207/RL-N14/SUITE_RECEIPT.json"

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

EXPECTED_RED_RULES = [
    {
        "crate": "rodas5p-integrators",
        "binary": "ppsw1_6b_contracts",
        "test_regex": r"^g3_protected_sources_are_byte_identical$",
        "label": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "ptsw2b_contracts",
        "test_regex": r"^h2_protected_sources_are_byte_identical$",
        "label": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_cartesian_contracts",
        "test_regex": r"^c1_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_reaction_contracts",
        "test_regex": r"^c7_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
    {
        "crate": "rodas5p-integrators",
        "binary": "mol_sphere_contracts",
        "test_regex": r"^c2_",
        "label": "MOL_R1_OPEN",
        "mol_r1_closed_by_epoch_v2": False,
    },
]

RUNNING_RE = re.compile(r"^\s*Running\s+(.+?)\s+\((.+?)\)\s*$")
DOCTEST_RE = re.compile(r"^\s*Doc-tests\s+(\S+)\s*$")
FAILED_LINE_RE = re.compile(r"^test\s+(\S+)\s+\.\.\.\s+FAILED\s*$")
RESULT_RE = re.compile(
    r"^test result:\s+(\w+)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+(\d+)\s+ignored;"
)


def binary_stem(header: str, path_part: str) -> str:
    if header.startswith("tests/"):
        return Path(header).stem
    if header.startswith("src/"):
        return "lib_unit"
    if header.startswith("doc-tests:"):
        return header
    base = Path(path_part).name
    return base.rsplit("-", 1)[0] if "-" in base else base


def run_crate(crate: str, env: dict[str, str]) -> dict:
    cmd = [
        "cargo",
        "test",
        "--locked",
        "-p",
        crate,
        "--release",
        "--no-fail-fast",
    ]
    t0 = time.monotonic()
    proc = subprocess.run(
        cmd,
        cwd=ROOT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    elapsed = round(time.monotonic() - t0, 2)
    current_bin = "unknown"
    failed_tests: list[dict] = []
    passed_groups = 0
    failed_groups = 0
    total_passed = 0
    total_failed = 0
    total_ignored = 0
    compile_errors: list[str] = []

    for line in proc.stdout.splitlines():
        m_run = RUNNING_RE.match(line)
        if m_run:
            current_bin = binary_stem(m_run.group(1), m_run.group(2))
            continue
        m_doc = DOCTEST_RE.match(line)
        if m_doc:
            current_bin = f"doc-tests:{m_doc.group(1)}"
            continue
        m_fail = FAILED_LINE_RE.match(line)
        if m_fail:
            failed_tests.append(
                {"crate": crate, "binary": current_bin, "test": m_fail.group(1)}
            )
            continue
        m_res = RESULT_RE.match(line)
        if m_res:
            status_word = m_res.group(1)
            p_cnt = int(m_res.group(2))
            f_cnt = int(m_res.group(3))
            i_cnt = int(m_res.group(4))
            total_passed += p_cnt
            total_failed += f_cnt
            total_ignored += i_cnt
            if status_word == "ok" and f_cnt == 0:
                passed_groups += 1
            else:
                failed_groups += 1
            continue
        if line.startswith("error: could not compile") or line.startswith("error[E"):
            compile_errors.append(line)

    return {
        "crate": crate,
        "command": " ".join(cmd),
        "exit_code": proc.returncode,
        "elapsed_s": elapsed,
        "passed_groups": passed_groups,
        "failed_groups": failed_groups,
        "total_passed": total_passed,
        "total_failed": total_failed,
        "total_ignored": total_ignored,
        "failed_tests": failed_tests,
        "compile_errors": compile_errors,
    }


def classify(all_failed: list[dict]) -> tuple[list[dict], list[dict], list[dict]]:
    matched_expected = []
    unexpected = []
    rule_hits = [0] * len(EXPECTED_RED_RULES)
    for item in all_failed:
        hit_idx = None
        for idx, rule in enumerate(EXPECTED_RED_RULES):
            if (
                item["crate"] == rule["crate"]
                and item["binary"] == rule["binary"]
                and re.search(rule["test_regex"], item["test"])
            ):
                hit_idx = idx
                break
        if hit_idx is not None:
            rule_hits[hit_idx] += 1
            rule = EXPECTED_RED_RULES[hit_idx]
            entry = {**item, "label": rule["label"]}
            if "mol_r1_closed_by_epoch_v2" in rule:
                entry["mol_r1_closed_by_epoch_v2"] = rule["mol_r1_closed_by_epoch_v2"]
            matched_expected.append(entry)
        else:
            unexpected.append(item)
    missing_expected = [
        EXPECTED_RED_RULES[i] for i, cnt in enumerate(rule_hits) if cnt == 0
    ]
    return matched_expected, unexpected, missing_expected


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()

    env = os.environ.copy()
    env["CARGO_BUILD_JOBS"] = "2"
    env["RUST_TEST_THREADS"] = "1"
    env["RAYON_NUM_THREADS"] = "1"

    rustc_ver = subprocess.check_output(["rustc", "--version"], text=True).strip()
    loadavg = Path("/proc/loadavg").read_text().strip()

    crates = ["rodas5p-krylov", "vigilode", "rodas5p-integrators"]
    results = []
    all_failed = []
    any_compile_err = False
    for c in crates:
        res = run_crate(c, env)
        results.append(res)
        all_failed.extend(res["failed_tests"])
        if res["compile_errors"]:
            any_compile_err = True
        if c in ("rodas5p-krylov", "vigilode") and res["exit_code"] != 0:
            any_compile_err = any_compile_err or (len(res["failed_tests"]) == 0)

    expected_reds, unexpected_reds, missing_expected = classify(all_failed)
    ok = (
        not any_compile_err
        and len(unexpected_reds) == 0
        and len(missing_expected) == 0
        and len(expected_reds) == 5
    )

    receipt = {
        "schema": "vigilode.referee-exec-20261207.labeled-suite.v1",
        "node_id": "RL-N14",
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "rustc_version": rustc_ver,
        "unit_discipline": {
            "CARGO_BUILD_JOBS": "2",
            "RUST_TEST_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "flags": "--locked --release --no-fail-fast",
        },
        "host_loadavg": loadavg,
        "governance": GOVERNANCE,
        "crates": results,
        "expected_reds_official_labels": expected_reds,
        "unexpected_reds": unexpected_reds,
        "missing_expected_reds": missing_expected,
        "exact_expected_red_match": ok,
        "status": "PASS" if ok else "FAIL",
    }

    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({
        "status": receipt["status"],
        "exact_expected_red_match": ok,
        "expected_reds_count": len(expected_reds),
        "unexpected_reds_count": len(unexpected_reds),
        "missing_expected_count": len(missing_expected),
        "expected_reds_official_labels": expected_reds,
        "unexpected_reds": unexpected_reds,
        "crate_summaries": [
            {
                "crate": r["crate"],
                "passed_groups": r["passed_groups"],
                "failed_groups": r["failed_groups"],
                "total_passed": r["total_passed"],
                "total_failed": r["total_failed"],
                "elapsed_s": r["elapsed_s"],
            }
            for r in results
        ],
    }, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
