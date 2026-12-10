#!/usr/bin/env python3
"""Execute Epoch v3 pre-cutover gates G-E3-2, G-E3-3, G-E3-4, and G-E3-6
serially under pinned toolchain 1.94.1, --locked, CARGO_NET_OFFLINE=true,
CARGO_BUILD_JOBS=2, RUST_TEST_THREADS=1, RAYON_NUM_THREADS=1.

Produces raw command receipts and logs in
research/epoch_v3_mass_fast_20261209/gate_receipts/ for Commit 1
(CODE_AND_GATES_BASELINE_COMMIT), containing zero cutover artifacts.
"""
from __future__ import annotations

import datetime
import hashlib
import json
import os
import subprocess
import sys
import time
from pathlib import Path

UNIT_DIR = Path(__file__).resolve().parent
WT = UNIT_DIR.parents[1]
GATE_DIR = UNIT_DIR / "gate_receipts"
LOG_DIR = GATE_DIR / "logs"

FIXED_ENV = {
    "CARGO_BUILD_JOBS": "2",
    "RUST_TEST_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "MKL_NUM_THREADS": "1",
    "CARGO_NET_OFFLINE": "true",
    "PYTHONDONTWRITEBYTECODE": "1",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_cmd(
    label: str,
    argv: list[str],
    *,
    expect_exit: int = 0,
    timeout: float = 900.0,
    extra_meta: dict | None = None,
) -> dict:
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
        "schema": "vigilode.epoch-v3.command-receipt.v1",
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
        "timed_out": False,
        "stdout_path": str(out_p.relative_to(WT)),
        "stderr_path": str(err_p.relative_to(WT)),
        "stdout_bytes": len(proc.stdout),
        "stderr_bytes": len(proc.stderr),
        "stdout_sha256": sha256_bytes(proc.stdout),
        "stderr_sha256": sha256_bytes(proc.stderr),
    }
    if extra_meta:
        receipt.update(extra_meta)
    (GATE_DIR / f"{label}.receipt.json").write_text(
        json.dumps(receipt, indent=2) + "\n", encoding="utf-8"
    )
    print(f"[{label}] exit={proc.returncode} (expect {expect_exit}) wall={wall:.2f}s", flush=True)
    if proc.returncode != expect_exit:
        sys.stderr.write(proc.stdout.decode("utf-8", errors="replace")[-1500:])
        sys.stderr.write(proc.stderr.decode("utf-8", errors="replace")[-1500:])
        raise RuntimeError(f"Command {label} exited {proc.returncode}, expected {expect_exit}")
    return receipt


def main() -> int:
    GATE_DIR.mkdir(parents=True, exist_ok=True)

    # 0. Toolchain witness
    run_cmd("G_E3_0_TOOLCHAIN_RUSTC", ["rustc", "--version"], expect_exit=0)
    run_cmd("G_E3_0_TOOLCHAIN_CARGO", ["cargo", "--version"], expect_exit=0)

    # 1. G-E3-2: immutable pins + preserved Epoch-v1 g3/h2 FAIL checks
    run_cmd(
        "G_E3_2_IMMUTABLE_PINS",
        [
            "python3",
            "-B",
            "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py",
        ],
        expect_exit=0,
    )
    run_cmd(
        "G_E3_2_LEGACY_G3_FAIL_PRESERVED",
        [
            "cargo",
            "test",
            "--locked",
            "--release",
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
        "G_E3_2_LEGACY_H2_FAIL_PRESERVED",
        [
            "cargo",
            "test",
            "--locked",
            "--release",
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

    # 2. G-E3-3: 22 G-E2-3 consumer/parity binaries + alg01/alg04_alg06 + epoch_v3 witness + vigilode contracts
    # Run rodas5p-core / rodas5p-integrators in --release (fast & exact) and vigilode contracts in --release too.
    g_e3_3_specs: list[tuple[str, str, bool]] = [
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
        ("rodas5p-integrators", "alg01_coupled_stage_target", False),
        ("rodas5p-integrators", "alg04_alg06", False),
        ("vigilode", "epoch_v3_mass_default_witness", False),
        ("vigilode", "default_path_golden", False),
        ("vigilode", "p0_contracts", False),
        ("vigilode", "mass_fast_contracts", False),
        ("vigilode", "capabilities_contracts", False),
        ("vigilode", "rl_n2_registered_variants_contracts", False),
        ("vigilode", "unified_frontend_contracts", False),
        ("vigilode", "api_policy_contracts", False),
    ]
    for crate, binary, nocapture in g_e3_3_specs:
        argv = [
            "cargo",
            "test",
            "--locked",
            "--release",
            "-p",
            crate,
            "--test",
            binary,
            "--",
            "--test-threads=1",
        ]
        if nocapture:
            argv.append("--nocapture")
        run_cmd(
            f"G_E3_3_{binary}",
            argv,
            expect_exit=0,
            extra_meta={"crate": crate, "test_binary": binary},
        )

    # Expected-red sentinel on Commit 1: epoch_v2_source_baseline_contracts fails solely on solve.rs
    run_cmd(
        "G_E3_3_EPOCH_V2_BASELINE_EXPECTED_RED",
        [
            "cargo",
            "test",
            "--locked",
            "--release",
            "-p",
            "rodas5p-integrators",
            "--test",
            "epoch_v2_source_baseline_contracts",
            "--",
            "--test-threads=1",
        ],
        expect_exit=101,
        extra_meta={"crate": "rodas5p-integrators", "test_binary": "epoch_v2_source_baseline_contracts"},
    )

    # 3. G-E3-4: 5 rodas5p-integrators feature-matrix builds + vigilode --all-targets (+ feature build) + AST self-test
    feature_builds = [
        (
            "G_E3_4_rodas5p_integrators_no_default_features",
            "rodas5p_integrators_no_default_features",
            ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--no-default-features"],
        ),
        (
            "G_E3_4_rodas5p_integrators_research_gates",
            "rodas5p_integrators_research_gates",
            ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "research-gates"],
        ),
        (
            "G_E3_4_rodas5p_integrators_retro_dictionary",
            "rodas5p_integrators_retro_dictionary",
            ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "retro-dictionary"],
        ),
        (
            "G_E3_4_rodas5p_integrators_polynomial_events",
            "rodas5p_integrators_polynomial_events",
            ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--features", "polynomial-events"],
        ),
        (
            "G_E3_4_rodas5p_integrators_all_features",
            "rodas5p_integrators_all_features",
            ["cargo", "check", "--locked", "-p", "rodas5p-integrators", "--all-features"],
        ),
        (
            "G_E3_4_vigilode_all_targets",
            "vigilode_all_targets",
            ["cargo", "check", "--locked", "-p", "vigilode", "--all-targets"],
        ),
        (
            "G_E3_4_vigilode_polynomial_events_structured",
            "vigilode_polynomial_events_structured",
            [
                "cargo",
                "check",
                "--locked",
                "-p",
                "vigilode",
                "--all-targets",
                "--features",
                "polynomial-events,structured",
            ],
        ),
    ]
    for label, build_id, argv in feature_builds:
        run_cmd(label, argv, expect_exit=0, extra_meta={"build_id": build_id})

    run_cmd(
        "G_E3_4_LIB_RS_AST_SELF_TEST",
        [
            "python3",
            "-B",
            "research/vigilode_release/20261206_owner_decisions/source_pins/extract_lib_rs_ast_manifest.py",
            "--lib-rs",
            "crates/rodas5p-integrators/src/lib.rs",
            "--self-test",
            "--output",
            str((GATE_DIR / "LIB_RS_AST_SELF_TEST.json").relative_to(WT)),
        ],
        expect_exit=0,
    )

    # 4. G-E3-6: default-off VR1-B 32-cell shipped policy (S) bit-identity witness
    run_cmd(
        "G_E3_6_VR1B_SHIPPED_S_32_CELLS",
        [
            "cargo",
            "run",
            "--manifest-path",
            "benchmarks/referee_20261207/runner/Cargo.toml",
            "--locked",
            "--release",
            "--bin",
            "vr1b_lineage_probe",
            "--",
            "docs/vigilode_vr1b_adaptive_krylov_20261129/REFERENCES.json",
            "S",
        ],
        expect_exit=0,
        timeout=900.0,
    )

    print("ALL_G_E3_PRECUTOVER_RECEIPTS_COMPLETE", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
