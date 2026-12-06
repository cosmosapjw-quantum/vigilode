#!/usr/bin/env python3
"""Execute Lane 2 pre-cutover gates G-E2-2, G-E2-3 (22 consumer test binaries),
and G-E2-4 (6 feature-matrix builds + lib.rs AST self-test) serially with pinned env."""
from __future__ import annotations

import datetime
import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

WT = Path("/home/cosmosapjw/worktrees/vigilode-owner-decisions-20261206")
UNIT = WT / "research/vigilode_release/20261206_owner_decisions"
GATE_DIR = UNIT / "source_pins/gate_receipts"
LOG_DIR = GATE_DIR / "logs"

FIXED_ENV = {
    "CARGO_BUILD_JOBS": "2",
    "RUST_TEST_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "MKL_NUM_THREADS": "1",
    "CARGO_NET_OFFLINE": "true",
    "CARGO_TARGET_DIR": "/home/cosmosapjw/vigilode-preserved/20261206-owner-decisions/target",
    "CARGO_PROFILE_DEV_DEBUG": "0",
    "CARGO_PROFILE_TEST_DEBUG": "0",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_cmd(label: str, argv: list[str], expect_exit: int = 0, timeout: float = 600.0) -> dict:
    env = os.environ.copy()
    env.update(FIXED_ENV)
    start_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()
    t0 = time.monotonic()
    proc = subprocess.run(
        argv,
        cwd=WT,
        env=env,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=timeout,
    )
    wall = round(time.monotonic() - t0, 6)
    end_utc = datetime.datetime.now(datetime.timezone.utc).isoformat()

    LOG_DIR.mkdir(parents=True, exist_ok=True)
    out_p = LOG_DIR / f"{label}.stdout.log"
    err_p = LOG_DIR / f"{label}.stderr.log"
    out_p.write_bytes(proc.stdout)
    err_p.write_bytes(proc.stderr)

    receipt = {
        "schema": "vigilode.owner-decisions.command-receipt.v1",
        "label": label,
        "argv": argv,
        "cwd": str(WT),
        "env": FIXED_ENV,
        "start_utc": start_utc,
        "end_utc": end_utc,
        "wall_seconds": wall,
        "exit_code": proc.returncode,
        "expected_exit_code": expect_exit,
        "passed": proc.returncode == expect_exit,
        "stdout_path": str(out_p.relative_to(WT)),
        "stderr_path": str(err_p.relative_to(WT)),
        "stdout_bytes": len(proc.stdout),
        "stderr_bytes": len(proc.stderr),
        "stdout_sha256": sha256_bytes(proc.stdout),
        "stderr_sha256": sha256_bytes(proc.stderr),
    }
    (GATE_DIR / f"{label}.receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
    print(f"[{label}] exit={proc.returncode} (expect {expect_exit}) wall={wall:.2f}s", flush=True)
    if proc.returncode != expect_exit:
        sys.stderr.write(proc.stdout.decode("utf-8", errors="replace")[-1500:])
        sys.stderr.write(proc.stderr.decode("utf-8", errors="replace")[-1500:])
        raise RuntimeError(f"Command {label} exited {proc.returncode}, expected {expect_exit}")
    return receipt


def main() -> int:
    GATE_DIR.mkdir(parents=True, exist_ok=True)

    # 1. G-E2-2 provenance verifier + preserved g3/h2 FAIL checks
    run_cmd(
        "G_E2_2_PROVENANCE_VERIFY",
        [
            "python3",
            "research/vigilode_release/20261206_frg/source_pins/verify_source_baseline.py",
            "--repo",
            ".",
            "--scope",
            "provenance",
            "--output",
            str((GATE_DIR / "PROVENANCE_VERIFY.json").relative_to(WT)),
        ],
        expect_exit=0,
    )
    run_cmd(
        "G_E2_2_LEGACY_G3_FAIL_PRESERVED",
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "rodas5p-integrators",
            "--test",
            "ppsw1_6b_contracts",
            "--",
            "--exact",
            "g3_protected_sources_are_byte_identical",
            "--test-threads=1",
        ],
        expect_exit=101,
    )
    run_cmd(
        "G_E2_2_LEGACY_H2_FAIL_PRESERVED",
        [
            "cargo",
            "test",
            "--locked",
            "-p",
            "rodas5p-integrators",
            "--test",
            "ptsw2b_contracts",
            "--",
            "--exact",
            "h2_protected_sources_are_byte_identical",
            "--test-threads=1",
        ],
        expect_exit=101,
    )

    # 2. G-E2-3: 22 required consumer binaries
    consumer_specs = [
        ("rodas5p-core", "core_contracts", False),
        ("rodas5p-core", "allocation_contracts", False),
        ("rodas5p-integrators", "frg_attempt_contract", False),
        ("rodas5p-integrators", "sp01_dupfix_adoption", False),
        ("rodas5p-integrators", "sequential_estimate_failure_contracts", False),
        ("rodas5p-integrators", "inner_forcing_resolution_contracts", False),
        ("rodas5p-integrators", "rnext07_model_epoch", False),
        ("rodas5p-integrators", "generic_problem_contracts", False),
        ("rodas5p-integrators", "frg_guard_contract", False),
        ("rodas5p-integrators", "a1_homotopy_counter_reconciliation", False),
        ("rodas5p-integrators", "adaptive_rodas_contracts", False),
        ("rodas5p-integrators", "clipped_controller_contracts", False),
        ("rodas5p-integrators", "r2_workspace_contracts", False),
        ("rodas5p-integrators", "mf_adaptive_shipped_bits", False),
        ("rodas5p-integrators", "mf_adaptive_contracts", False),
        ("rodas5p-integrators", "current_w_projection_contracts", False),
        ("rodas5p-integrators", "current_w_v2_contracts", False),
        ("rodas5p-integrators", "uc_mf_preconditioner_slot_contracts", False),
        ("rodas5p-integrators", "g1_physical_krylov_contracts", False),
        ("rodas5p-integrators", "s04_defect_contracts", False),
        ("rodas5p-integrators", "g3_consumer_and_fastlane_contracts", False),
        ("rodas5p-integrators", "epoch_v2_constructor_delta_contracts", True),
    ]
    for crate, binary, nocapture in consumer_specs:
        argv = ["cargo", "test", "--locked", "-p", crate, "--test", binary, "--", "--test-threads=1"]
        if nocapture:
            argv.append("--nocapture")
        run_cmd(f"G_E2_3_{binary}", argv, expect_exit=0)

    # 3. G-E2-4: 5 rodas5p-integrators feature-matrix builds + vigilode --all-targets + AST self-test
    feature_builds = [
        ("G_E2_4_no_default_features", ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--no-default-features"]),
        ("G_E2_4_research_gates", ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "research-gates"]),
        ("G_E2_4_retro_dictionary", ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "retro-dictionary"]),
        ("G_E2_4_polynomial_events", ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "polynomial-events"]),
        ("G_E2_4_all_features", ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--all-features"]),
        ("G_E2_4_vigilode_all_targets", ["cargo", "check", "--locked", "-p", "vigilode", "--all-targets"]),
    ]
    for label, argv in feature_builds:
        run_cmd(label, argv, expect_exit=0)

    run_cmd(
        "G_E2_4_LIB_RS_AST_SELF_TEST",
        [
            "python3",
            "research/vigilode_release/20261206_owner_decisions/source_pins/extract_lib_rs_ast_manifest.py",
            "--lib-rs",
            "crates/rodas5p-integrators/src/lib.rs",
            "--self-test",
            "--output",
            str((GATE_DIR / "LIB_RS_AST_SELF_TEST.json").relative_to(WT)),
        ],
        expect_exit=0,
    )
    print("ALL_G_E2_2_3_4_RECEIPTS_COMPLETE", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
