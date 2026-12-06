#!/usr/bin/env python3
"""Run Step 5 full primary verification suite sequentially as sole Cargo owner
and write native/COMMAND_INDEX.json."""
from __future__ import annotations

import json
import os
import pathlib
import subprocess
import sys
from typing import Any

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206")
UNIT_DIR = WT / "research/vigilode_release/20261206_blockers"
RUN_BOUNDED = UNIT_DIR / "scripts/run_bounded.py"
OUT_DIR = UNIT_DIR / "native/logs"
INDEX_JSON = UNIT_DIR / "native/COMMAND_INDEX.json"

NEG_LITERAL = "the merged hook accepted a stage solution with residual"


def invoke(
    label: str,
    argv: list[str],
    budget: int,
    extra_env: dict[str, str] | None = None,
    expect_nonzero_with_literal: str | None = None,
) -> dict[str, Any]:
    env = os.environ.copy()
    if extra_env:
        env.update(extra_env)
    cmd = [
        "python3",
        str(RUN_BOUNDED),
        "--label",
        label,
        "--cwd",
        str(WT),
        "--out-dir",
        str(OUT_DIR),
        "--budget",
        str(budget),
        "--",
        *argv,
    ]
    res = subprocess.run(cmd, env=env, capture_output=True, text=True, check=False)
    receipt = json.loads((OUT_DIR / f"{label}.receipt.json").read_text())
    stdout_txt = (OUT_DIR / f"{label}.stdout.log").read_text(errors="replace")
    stderr_txt = (OUT_DIR / f"{label}.stderr.log").read_text(errors="replace")

    if expect_nonzero_with_literal is not None:
        combined = stdout_txt + "\n" + stderr_txt
        matched = expect_nonzero_with_literal in combined
        passed = (
            receipt["exit_code"] != 0
            and not receipt["timed_out"]
            and matched
        )
        receipt["expected_mode"] = "NEGATIVE_CONTROL_NONZERO_WITH_LITERAL"
        receipt["expected_literal"] = expect_nonzero_with_literal
        receipt["expected_literal_matched"] = matched
        receipt["gate_passed"] = passed
    else:
        passed = receipt["exit_code"] == 0 and not receipt["timed_out"]
        receipt["expected_mode"] = "EXIT_ZERO"
        receipt["gate_passed"] = passed

    print(
        f"{label}: exit={receipt['exit_code']} timeout={receipt['timed_out']} "
        f"wall={receipt['wall_seconds']:.2f}s passed={receipt['gate_passed']}",
        flush=True,
    )
    return receipt


def main() -> int:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    results: list[dict[str, Any]] = []

    commands: list[tuple[str, list[str], int, dict[str, str] | None, str | None]] = [
        (
            "PRIMARY_FMT",
            [
                "cargo",
                "fmt",
                "--check",
                "-p",
                "vigilode",
                "-p",
                "rodas5p-core",
                "-p",
                "rodas5p-krylov",
                "-p",
                "rodas5p-integrators",
            ],
            120,
            None,
            None,
        ),
        (
            "PRIMARY_CLIPPY_ALL_TARGETS",
            [
                "cargo",
                "clippy",
                "-p",
                "vigilode",
                "-p",
                "rodas5p-core",
                "--all-targets",
                "--locked",
                "--no-deps",
                "--",
                "-D",
                "warnings",
            ],
            600,
            None,
            None,
        ),
        (
            "PRIMARY_RUSTDOC",
            [
                "cargo",
                "doc",
                "-p",
                "vigilode",
                "-p",
                "vigilode-coupled",
                "--no-deps",
                "--locked",
            ],
            300,
            {"RUSTDOCFLAGS": "-D warnings"},
            None,
        ),
        (
            "PRIMARY_POLYNOMIAL_EVENTS",
            [
                "cargo",
                "check",
                "--locked",
                "-p",
                "vigilode",
                "--features",
                "polynomial-events",
                "--lib",
                "--tests",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_BENCH_TESTS",
            [
                "cargo",
                "test",
                "--manifest-path",
                "crates/vigilode-bench/Cargo.toml",
                "--locked",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_DENSE_CACHE",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--lib",
                "dense_cache_regressions",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_EVO_W06",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "evo_wave06_contracts",
                "--test",
                "evo_wave06_alloc_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_RELEASE_PREP",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "release_prep_native_contracts",
                "--test",
                "prepared_sparse_interior_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_IMEX_PEERS",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "imex_adversarial_peer_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_IMEX_FRG_POS",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "imex_frg_router_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_MERGED_HOOK_NEG_CONTROL",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "rodas5p-integrators",
                "--test",
                "stage_clients_krylov_contracts",
                "--",
                "--ignored",
                "--exact",
                "merged_hook_solution_meets_the_protected_threshold",
                "--test-threads=1",
            ],
            120,
            None,
            NEG_LITERAL,
        ),
        (
            "PRIMARY_REG_CORE_FRG",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "rodas5p-core",
                "--test",
                "frg_connection",
                "--test",
                "frg_imex_algebra_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
            None,
            None,
        ),
        (
            "PRIMARY_REG_SPATIAL_FAST",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "spatial_adjoint_contracts",
                "--",
                "--exact",
                "live_heap_and_counts_add_contract",
                "--test-threads=1",
            ],
            120,
            None,
            None,
        ),
        (
            "PRIMARY_REG_SPATIAL_MASS",
            [
                "cargo",
                "test",
                "--locked",
                "-p",
                "vigilode",
                "--test",
                "spatial_adjoint_contracts",
                "--",
                "--exact",
                "actual_mass_goal_uses_no_time_integration",
                "--test-threads=1",
            ],
            120,
            None,
            None,
        ),
    ]

    for label, argv, budget, extra_env, neg_lit in commands:
        results.append(invoke(label, argv, budget, extra_env, neg_lit))

    # Verify 38 immutable protected files
    pins_proc = subprocess.run(
        ["python3", str(UNIT_DIR / "scripts/verify_immutable_pins.py")],
        capture_output=True,
        text=True,
        check=False,
    )
    pins_report = json.loads(pins_proc.stdout)

    all_passed = all(r["gate_passed"] for r in results) and pins_report["all_match"]
    index = {
        "schema": "vigilode.blockers-primary-command-index.v1",
        "unit": "VIGILODE-REL-BLOCKERS-20261206",
        "all_primary_gates_passed": all_passed,
        "total_commands": len(results),
        "passed_commands": sum(1 for r in results if r["gate_passed"]),
        "immutable_pins": pins_report,
        "commands": results,
    }
    INDEX_JSON.write_text(json.dumps(index, indent=2) + "\n")
    print(f"PRIMARY_SUITE_COMPLETE all_passed={all_passed} ({index['passed_commands']}/{index['total_commands']})")
    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
