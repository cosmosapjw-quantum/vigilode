#!/usr/bin/env python3
"""Verify all 5 pre-cutover gates (G-E2-1..G-E2-5) for Dual-Epoch v2 activation.

Strictly read-only against repository sources and legacy guards. Exits 0 ONLY when
all 5 gates pass on --code-commit (Commit 1) and writes GATES_E2_VERIFICATION_RESULT.json.
"""
from __future__ import annotations

import argparse
import datetime
import gzip
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
from typing import Any


LEGACY_V1_SENTINEL_COMMIT = "9daf78fdb5e76db0b5ecb522c0fef86b3027e01f"
SELECTED_472004029_COMMIT = "472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a"
EXPECTED_DECISION_ID = "OD-REL-EPOCH-V2-20261206"
EXPECTED_REPORTING_STATUS = (
    "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD-REL-EPOCH-V2-20261206"
)

OWNER_DECISION_REL = (
    "research/vigilode_release/20261206_next/source_pins/OWNER_DECISION_DUAL_EPOCH_V2.json"
)
FRG_SOURCE_PINS_REL = "research/vigilode_release/20261206_frg/source_pins"
CUTOVER_TEST_REL = "crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs"

LEGACY_GUARDS = [
    (
        "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs",
        "d4205e029680c4cb8a9b68a2b3339f36299463e750363a0d7183b4af8a7f1c46",
        "research/vigilode_release/20261206_frg/source_pins/original_tests/ppsw1_6b_contracts.rs",
    ),
    (
        "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs",
        "a1d6dc6d8e604dfab0444c85bea557a74232548a51b46ac9dd0211a6a8f0188e",
        "research/vigilode_release/20261206_frg/source_pins/original_tests/ptsw2b_contracts.rs",
    ),
]

LEGACY_FAIL_RECEIPTS = [
    (
        "09_repro_normal_ppsw1_6b",
        "research/vigilode_release/20261205_full_gate/reproductions/09_repro_normal_ppsw1_6b.receipt.json",
        101,
    ),
    (
        "10_repro_normal_ptsw2b",
        "research/vigilode_release/20261205_full_gate/reproductions/10_repro_normal_ptsw2b.receipt.json",
        101,
    ),
]

REQUIRED_CONSUMER_TESTS: list[tuple[str, str]] = [
    ("rodas5p-integrators", "frg_attempt_contract"),
    ("rodas5p-integrators", "sp01_dupfix_adoption"),
    ("rodas5p-integrators", "sequential_estimate_failure_contracts"),
    ("rodas5p-integrators", "inner_forcing_resolution_contracts"),
    ("rodas5p-integrators", "rnext07_model_epoch"),
    ("rodas5p-integrators", "generic_problem_contracts"),
    ("rodas5p-integrators", "frg_guard_contract"),
    ("rodas5p-integrators", "a1_homotopy_counter_reconciliation"),
    ("rodas5p-integrators", "adaptive_rodas_contracts"),
    ("rodas5p-integrators", "clipped_controller_contracts"),
    ("rodas5p-integrators", "r2_workspace_contracts"),
    ("rodas5p-core", "core_contracts"),
    ("rodas5p-core", "allocation_contracts"),
    ("rodas5p-integrators", "mf_adaptive_shipped_bits"),
    ("rodas5p-integrators", "mf_adaptive_contracts"),
    ("rodas5p-integrators", "current_w_projection_contracts"),
    ("rodas5p-integrators", "current_w_v2_contracts"),
    ("rodas5p-integrators", "uc_mf_preconditioner_slot_contracts"),
    ("rodas5p-integrators", "g1_physical_krylov_contracts"),
    ("rodas5p-integrators", "s04_defect_contracts"),
    ("rodas5p-integrators", "g3_consumer_and_fastlane_contracts"),
]

# Pre-existing ignored tests already present at baseline 472004029d.
BASELINE_ALLOWED_IGNORED_NAMES: dict[str, set[str]] = {
    "sp01_dupfix_adoption": {"export_runs"},
}

REQUIRED_FEATURE_BUILDS: list[dict[str, Any]] = [
    {
        "label": "FEAT_NO_DEFAULT",
        "crate": "rodas5p-integrators",
        "required_tokens": ["--no-default-features"],
        "forbidden_tokens": ["--features", "--all-features"],
    },
    {
        "label": "FEAT_RESEARCH_GATES",
        "crate": "rodas5p-integrators",
        "required_tokens": ["--features", "research-gates"],
        "forbidden_tokens": ["--all-features"],
    },
    {
        "label": "FEAT_RETRO_DICTIONARY",
        "crate": "rodas5p-integrators",
        "required_tokens": ["--features", "retro-dictionary"],
        "forbidden_tokens": ["--all-features"],
    },
    {
        "label": "FEAT_POLYNOMIAL_EVENTS",
        "crate": "rodas5p-integrators",
        "required_tokens": ["--features", "polynomial-events"],
        "forbidden_tokens": ["--all-features"],
    },
    {
        "label": "FEAT_ALL_FEATURES",
        "crate": "rodas5p-integrators",
        "required_tokens": ["--all-features"],
        "forbidden_tokens": [],
    },
    {
        "label": "FEAT_VIGILODE_ALL_TARGETS",
        "crate": "vigilode",
        "required_tokens": ["--all-targets"],
        "forbidden_tokens": [],
    },
]

EXPECTED_LIB_RS_COUNTS = {
    "total_mod_declarations": 135,
    "total_pub_mod_declarations": 64,
    "total_private_mod_declarations": 71,
    "total_pub_use_symbols": 1065,
}

TEST_RESULT_RE = re.compile(
    r"test result:\s+(ok|FAILED)\.\s+"
    r"(\d+)\s+passed;\s+"
    r"(\d+)\s+failed;\s+"
    r"(\d+)\s+ignored;\s+"
    r"(\d+)\s+measured;\s+"
    r"(\d+)\s+filtered out"
)
IGNORED_TEST_LINE_RE = re.compile(r"^test\s+(\S+)\s+\.\.\.\s+ignored\b", re.MULTILINE)
IGNORE_ATTR_RE = re.compile(r"#\[ignore(?:\s*=|\s*\(|\])")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def git_output(worktree: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", *args], cwd=worktree)


def git_run(worktree: Path, *args: str) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        ["git", *args],
        cwd=worktree,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )


def read_stream_from_receipt(
    receipt: dict[str, Any], receipt_path: Path, stream_name: str
) -> tuple[bytes | None, dict[str, Any]]:
    """Read stdout/stderr bytes referenced by a receipt and verify recorded SHA-256."""
    meta = receipt.get(stream_name)
    expected_sha: str | None = None
    candidate_paths: list[Path] = []
    compressed = False

    if isinstance(meta, dict):
        expected_sha = meta.get("uncompressed_sha256") or meta.get("sha256")
        compressed = bool(meta.get("compressed", False))
        raw_p = meta.get("path")
        if isinstance(raw_p, str) and raw_p:
            p = Path(raw_p)
            candidate_paths.append(p)
            candidate_paths.append(receipt_path.parent / p.name)
    else:
        raw_p = receipt.get(f"{stream_name}_path")
        expected_sha = receipt.get(f"{stream_name}_sha256")
        if isinstance(raw_p, str) and raw_p:
            p = Path(raw_p)
            candidate_paths.append(p)
            candidate_paths.append(receipt_path.parent / p.name)

    label = receipt.get("label") or receipt_path.name.removesuffix(".receipt.json")
    candidate_paths.append(receipt_path.parent / f"{label}.{stream_name}.log")
    candidate_paths.append(receipt_path.parent / f"{label}.{stream_name}.log.gz")

    chosen: Path | None = None
    for cand in candidate_paths:
        if cand.is_file():
            chosen = cand
            break

    if chosen is None:
        return None, {
            "found": False,
            "sha256_verified": False,
            "error": f"{stream_name} log file not found",
        }

    raw = chosen.read_bytes()
    if compressed or chosen.suffix == ".gz":
        data = gzip.decompress(raw)
    else:
        data = raw

    actual_sha = sha256_bytes(data)
    sha_ok = expected_sha is None or actual_sha == expected_sha
    return data, {
        "found": True,
        "path": str(chosen),
        "bytes": len(data),
        "actual_sha256": actual_sha,
        "expected_sha256": expected_sha,
        "sha256_verified": sha_ok,
    }


def check_gate_1(
    worktree: Path, code_commit: str
) -> tuple[dict[str, Any], dict[str, Any] | None, list[str]]:
    """G-E2-1: Validate OWNER_DECISION_DUAL_EPOCH_V2.json."""
    failures: list[str] = []
    disk_path = worktree / OWNER_DECISION_REL
    if not disk_path.is_file():
        failures.append(f"G-E2-1: missing on disk: {OWNER_DECISION_REL}")
        return {"status": "FAIL", "failures": failures}, None, failures

    disk_bytes = disk_path.read_bytes()
    disk_sha = sha256_bytes(disk_bytes)

    git_res = git_run(worktree, "show", f"{code_commit}:{OWNER_DECISION_REL}")
    committed_matches_disk = False
    if git_res.returncode != 0:
        failures.append(
            f"G-E2-1: {OWNER_DECISION_REL} is not committed in {code_commit}"
        )
    else:
        committed_sha = sha256_bytes(git_res.stdout)
        committed_matches_disk = committed_sha == disk_sha
        if not committed_matches_disk:
            failures.append(
                f"G-E2-1: worktree {OWNER_DECISION_REL} ({disk_sha}) differs from "
                f"{code_commit} ({committed_sha})"
            )

    try:
        doc = json.loads(disk_bytes.decode("utf-8"))
    except Exception as exc:
        failures.append(f"G-E2-1: invalid JSON in {OWNER_DECISION_REL}: {exc}")
        return {"status": "FAIL", "failures": failures}, None, failures

    checks: dict[str, bool] = {
        "schema_valid": doc.get("schema") == "vigilode.owner-decision.dual-epoch-v2.v1",
        "decision_id_valid": doc.get("decision_id") == EXPECTED_DECISION_ID,
        "selected_option_valid": doc.get("selected_option")
        == "OPTION_A_DUAL_EPOCH_NON_DESTRUCTIVE",
        "vr2a_no_repin_preserved": doc.get("vr2a_no_repin_preserved") is True,
        "two_commit_separation_required": doc.get("two_commit_separation_required") is True,
        "legacy_v1_guards_untouched_valid": doc.get("legacy_v1_guards_untouched")
        == [
            "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs",
            "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs",
        ],
        "legacy_v1_reporting_status_valid": doc.get("legacy_v1_reporting_status")
        == EXPECTED_REPORTING_STATUS,
        "committed_matches_disk": committed_matches_disk,
    }

    acks = doc.get("non_equivalence_acknowledgments")
    mf_ack_ok = False
    lib_ack_ok = False
    if isinstance(acks, list):
        for entry in acks:
            if not isinstance(entry, dict):
                continue
            blob = json.dumps(entry, sort_keys=True)
            path_val = entry.get("path", "")
            if path_val == "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs":
                mf_ack_ok = (
                    entry.get("acknowledged_by_owner") is True
                    and entry.get("equivalence_with_v1_claimed") is False
                    and "frg_eta_weights" in blob
                    and "jvp_operator" in blob
                    and "Rodas5pMfFastWorkspace::new" in blob
                    and "Stage0ProbeReceipt" in blob
                )
            elif path_val == "crates/rodas5p-integrators/src/lib.rs":
                lib_ack_ok = (
                    entry.get("acknowledged_by_owner") is True
                    and entry.get("equivalence_with_v1_claimed") is False
                    and "research-gates" in blob
                    and "w5_frozen" in blob
                    and "187" in blob
                    and "default = []" in blob
                )
    checks["mf_fast_non_equivalence_acknowledged"] = mf_ack_ok
    checks["lib_rs_non_equivalence_acknowledged"] = lib_ack_ok

    for key, passed in checks.items():
        if not passed:
            failures.append(f"G-E2-1: check failed: {key}")

    gate = {
        "status": "PASS" if not failures else "FAIL",
        "owner_decision_path": OWNER_DECISION_REL,
        "owner_decision_sha256": disk_sha,
        "decision_id": doc.get("decision_id"),
        "selected_option": doc.get("selected_option"),
        "checks": checks,
        "failures": failures,
    }
    return gate, doc, failures


def check_gate_2(
    worktree: Path, code_commit: str
) -> tuple[dict[str, Any], list[str]]:
    """G-E2-2: Read-only provenance, 16-file lineage stability, g3/h2 snapshots, full crates/** delta."""
    failures: list[str] = []

    # 1. Ancestry checks
    anc_v1_to_472 = (
        git_run(
            worktree,
            "merge-base",
            "--is-ancestor",
            LEGACY_V1_SENTINEL_COMMIT,
            SELECTED_472004029_COMMIT,
        ).returncode
        == 0
    )
    anc_472_to_code = (
        git_run(
            worktree,
            "merge-base",
            "--is-ancestor",
            SELECTED_472004029_COMMIT,
            code_commit,
        ).returncode
        == 0
    )
    if not anc_v1_to_472:
        failures.append("G-E2-2: Epoch v1 sentinel is not an ancestor of 472004029d")
    if not anc_472_to_code:
        failures.append(f"G-E2-2: 472004029d is not an ancestor of {code_commit}")

    # 2. Run verify_source_baseline.py --scope provenance
    verify_script = worktree / FRG_SOURCE_PINS_REL / "verify_source_baseline.py"
    prov_proc = subprocess.run(
        [
            sys.executable,
            "-B",
            str(verify_script),
            "--repo",
            str(worktree),
            "--scope",
            "provenance",
        ],
        cwd=worktree,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
    )
    prov_parsed: dict[str, Any] | None = None
    if prov_proc.returncode != 0:
        failures.append(
            f"G-E2-2: verify_source_baseline.py --scope provenance exited {prov_proc.returncode}"
        )
    else:
        try:
            prov_parsed = json.loads(prov_proc.stdout)
        except Exception as exc:
            failures.append(
                f"G-E2-2: failed to parse verify_source_baseline.py JSON output: {exc}"
            )
    if prov_parsed is not None:
        if prov_parsed.get("provenance_checks_satisfied") is not True:
            failures.append("G-E2-2: provenance_checks_satisfied is not True")
        if prov_parsed.get("legacy_gate_status") != "FAIL_PRESERVED":
            failures.append("G-E2-2: legacy_gate_status != FAIL_PRESERVED")
        if prov_parsed.get("legacy_lib_allowlist_still_fails_on_selected_baseline") is not True:
            failures.append("G-E2-2: legacy_lib_allowlist_still_fails_on_selected_baseline != True")

    # 3. Check all 16 Epoch v1 lineage files at code_commit AND in worktree
    selected_manifest_path = worktree / FRG_SOURCE_PINS_REL / "SELECTED_SOURCE_BASELINE.json"
    selected_manifest = json.loads(selected_manifest_path.read_text(encoding="utf-8"))
    history_path = worktree / FRG_SOURCE_PINS_REL / "HISTORY_DISCOVERY.json"
    history_doc = json.loads(history_path.read_text(encoding="utf-8"))
    changed_from_v1_map: dict[str, bool] = {
        item["path"]: bool(item["changed"]) for item in history_doc["pins"]
    }
    changed_from_v1_map["crates/rodas5p-integrators/src/lib.rs"] = True
    changed_from_v1_map["crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs"] = False

    core_16_rows: list[dict[str, Any]] = []
    core_16_paths: set[str] = set()
    drift_16_count = 0
    for item in selected_manifest["files"]:
        rel_path = item["path"]
        core_16_paths.add(rel_path)
        exp_sha = item["sha256"]
        exp_blob = item["git_blob"]

        blob_res = git_run(worktree, "rev-parse", f"{code_commit}:{rel_path}")
        show_res = git_run(worktree, "show", f"{code_commit}:{rel_path}")
        commit_blob = blob_res.stdout.decode().strip() if blob_res.returncode == 0 else None
        commit_bytes = show_res.stdout if show_res.returncode == 0 else None
        commit_sha = sha256_bytes(commit_bytes) if commit_bytes is not None else None
        commit_len = len(commit_bytes) if commit_bytes is not None else None

        disk_p = worktree / rel_path
        disk_sha = sha256_file(disk_p) if disk_p.is_file() else None

        blob_ok = commit_blob == exp_blob
        sha_ok = commit_sha == exp_sha
        disk_ok = disk_sha == exp_sha
        if not (blob_ok and sha_ok and disk_ok):
            drift_16_count += 1
            failures.append(
                f"G-E2-2: 16-file lineage drift on {rel_path}: "
                f"blob_ok={blob_ok}, commit_sha_ok={sha_ok}, disk_sha_ok={disk_ok}"
            )
        core_16_rows.append(
            {
                "path": rel_path,
                "git_blob_sha1": commit_blob,
                "sha256": commit_sha,
                "bytes": commit_len,
                "expected_472004029_blob_sha1": exp_blob,
                "expected_472004029_sha256": exp_sha,
                "commit_matches_472004029": blob_ok and sha_ok,
                "worktree_matches_472004029": disk_ok,
                "changed_from_v1": changed_from_v1_map.get(rel_path, False),
                "changed_from_472004029": not (blob_ok and sha_ok),
                "v1_ancestor_verified": anc_v1_to_472 and anc_472_to_code,
            }
        )
    if len(core_16_rows) != 16:
        failures.append(f"G-E2-2: expected 16 core lineage files, found {len(core_16_rows)}")

    # 4. Check g3/h2 test files against original_tests/ snapshots AND historical FAIL receipts
    legacy_guard_rows: list[dict[str, Any]] = []
    for test_rel, expected_sha, snap_rel in LEGACY_GUARDS:
        snap_path = worktree / snap_rel
        test_path = worktree / test_rel
        snap_sha = sha256_file(snap_path) if snap_path.is_file() else None
        disk_sha = sha256_file(test_path) if test_path.is_file() else None
        show_res = git_run(worktree, "show", f"{code_commit}:{test_rel}")
        commit_sha = sha256_bytes(show_res.stdout) if show_res.returncode == 0 else None
        ok = snap_sha == expected_sha and disk_sha == expected_sha and commit_sha == expected_sha
        if not ok:
            failures.append(
                f"G-E2-2: legacy guard snapshot mismatch for {test_rel}: "
                f"snap={snap_sha}, disk={disk_sha}, commit={commit_sha}"
            )
        legacy_guard_rows.append(
            {
                "path": test_rel,
                "snapshot_path": snap_rel,
                "expected_sha256": expected_sha,
                "snapshot_sha256": snap_sha,
                "commit_sha256": commit_sha,
                "worktree_sha256": disk_sha,
                "exact_match": ok,
            }
        )

    fail_receipt_rows: list[dict[str, Any]] = []
    for rec_id, rec_rel, exp_exit in LEGACY_FAIL_RECEIPTS:
        rec_p = worktree / rec_rel
        if not rec_p.is_file():
            failures.append(f"G-E2-2: historical v1 FAIL receipt missing: {rec_rel}")
            fail_receipt_rows.append({"id": rec_id, "path": rec_rel, "present": False})
            continue
        rec_data = json.loads(rec_p.read_text(encoding="utf-8"))
        ok = rec_data.get("exit_code") == exp_exit
        if not ok:
            failures.append(
                f"G-E2-2: historical v1 FAIL receipt {rec_rel} exit_code={rec_data.get('exit_code')} != {exp_exit}"
            )
        fail_receipt_rows.append(
            {
                "id": rec_id,
                "path": rec_rel,
                "present": True,
                "sha256": sha256_file(rec_p),
                "exit_code": rec_data.get("exit_code"),
                "preserved_ok": ok,
            }
        )

    # 5. Enumerate 100% of crates/** changed/added/deleted between 472004029d and code_commit
    diff_raw = git_output(
        worktree,
        "diff",
        "--no-renames",
        "--name-status",
        SELECTED_472004029_COMMIT,
        code_commit,
        "--",
        "crates/",
    ).decode("utf-8")

    adjacent_rows: list[dict[str, Any]] = []
    overlap_paths: list[str] = []
    cutover_test_prematurely_present = False

    for line in sorted(l for l in diff_raw.splitlines() if l.strip()):
        parts = line.split("\t", 1)
        if len(parts) != 2:
            failures.append(f"G-E2-2: unexpected git diff --name-status line: {line}")
            continue
        status_code, rel_path = parts[0].strip(), parts[1].strip()
        if rel_path in core_16_paths:
            overlap_paths.append(rel_path)
        if rel_path == CUTOVER_TEST_REL:
            cutover_test_prematurely_present = True

        if status_code == "D":
            disk_absent = not (worktree / rel_path).exists()
            if not disk_absent:
                failures.append(
                    f"G-E2-2: deleted crate file {rel_path} still exists in worktree"
                )
            adjacent_rows.append(
                {
                    "path": rel_path,
                    "git_status": status_code,
                    "deleted": True,
                    "git_blob_sha1": None,
                    "sha256": None,
                    "bytes": 0,
                    "worktree_matches_commit": disk_absent,
                }
            )
        else:
            blob_sha = git_output(worktree, "rev-parse", f"{code_commit}:{rel_path}").decode().strip()
            blob_bytes = git_output(worktree, "show", f"{code_commit}:{rel_path}")
            c_sha = sha256_bytes(blob_bytes)
            disk_p = worktree / rel_path
            disk_ok = disk_p.is_file() and sha256_file(disk_p) == c_sha
            if not disk_ok:
                failures.append(
                    f"G-E2-2: worktree file {rel_path} does not match committed {code_commit} SHA-256"
                )
            adjacent_rows.append(
                {
                    "path": rel_path,
                    "git_status": status_code,
                    "deleted": False,
                    "git_blob_sha1": blob_sha,
                    "sha256": c_sha,
                    "bytes": len(blob_bytes),
                    "worktree_matches_commit": disk_ok,
                }
            )

    adjacent_rows.sort(key=lambda r: r["path"])
    if overlap_paths:
        failures.append(
            f"G-E2-2: crates/** delta overlaps core 16 legacy lineage files: {overlap_paths}"
        )
    if cutover_test_prematurely_present or git_run(
        worktree, "cat-file", "-e", f"{code_commit}:{CUTOVER_TEST_REL}"
    ).returncode == 0:
        failures.append(
            f"G-E2-2: two-commit separation violated: {CUTOVER_TEST_REL} already exists in {code_commit}"
        )

    gate = {
        "status": "PASS" if not failures else "FAIL",
        "ancestry": {
            "v1_is_ancestor_of_472004029": anc_v1_to_472,
            "472004029_is_ancestor_of_code_commit": anc_472_to_code,
        },
        "verify_source_baseline_provenance": {
            "exit_code": prov_proc.returncode,
            "provenance_checks_satisfied": (
                prov_parsed.get("provenance_checks_satisfied") if prov_parsed else False
            ),
            "legacy_gate_status": (
                prov_parsed.get("legacy_gate_status") if prov_parsed else None
            ),
            "stdout_sha256": sha256_bytes(prov_proc.stdout.encode("utf-8")),
        },
        "core_16_drift_count": drift_16_count,
        "core_16_legacy_lineage_files": core_16_rows,
        "legacy_guard_snapshots": legacy_guard_rows,
        "legacy_fail_receipts_preserved": fail_receipt_rows,
        "adjacent_crate_files_changed_since_472004029_count": len(adjacent_rows),
        "adjacent_overlap_with_core_16_count": len(overlap_paths),
        "two_commit_separation_cutover_absent_in_commit_1": not cutover_test_prematurely_present,
        "adjacent_crate_files_changed_since_472004029": adjacent_rows,
        "failures": failures,
    }
    return gate, failures


def _argv_matches_consumer_test(argv: list[str], expected_crate: str, test_name: str) -> bool:
    if not argv or Path(argv[0]).name != "cargo":
        return False
    if "test" not in argv:
        return False
    has_test = False
    for idx, tok in enumerate(argv):
        if tok == "--test" and idx + 1 < len(argv) and argv[idx + 1] == test_name:
            has_test = True
        elif tok == f"--test={test_name}":
            has_test = True
    if not has_test:
        return False
    # If package flag is present, verify it matches expected_crate.
    for idx, tok in enumerate(argv):
        if tok in ("-p", "--package") and idx + 1 < len(argv):
            if argv[idx + 1] != expected_crate:
                return False
        elif tok.startswith("--package="):
            if tok.split("=", 1)[1] != expected_crate:
                return False
    return True


def _locate_consumer_receipt(
    receipts_dir: Path, expected_crate: str, test_name: str
) -> tuple[Path | None, str | None]:
    exact = receipts_dir / f"{test_name}.receipt.json"
    if exact.is_file():
        return exact, None

    matches: list[Path] = []
    for cand in sorted(receipts_dir.glob("*.receipt.json")):
        if cand.name == "G_E2_3_CONSTRUCTOR_WITNESS.receipt.json":
            continue
        try:
            data = json.loads(cand.read_text(encoding="utf-8"))
        except Exception:
            continue
        argv = data.get("argv")
        label = str(data.get("label", ""))
        if isinstance(argv, list) and _argv_matches_consumer_test(
            [str(x) for x in argv], expected_crate, test_name
        ):
            matches.append(cand)
        elif label == test_name or label.endswith(f"_{test_name}"):
            matches.append(cand)

    if len(matches) == 1:
        return matches[0], None
    if len(matches) > 1:
        return None, f"ambiguous receipt match for {test_name}: {[m.name for m in matches]}"
    return None, f"missing receipt for {test_name}"


def _count_source_ignores(worktree: Path, commit: str, rel_path: str) -> int | None:
    res = git_run(worktree, "show", f"{commit}:{rel_path}")
    if res.returncode != 0:
        return None
    text = res.stdout.decode("utf-8", errors="replace")
    return len(IGNORE_ATTR_RE.findall(text))


def check_gate_3(
    worktree: Path, code_commit: str, consumer_receipts_dir: Path
) -> tuple[dict[str, Any], list[str]]:
    """G-E2-3: Verify all 21 native consumer test receipts + constructor witness receipt."""
    failures: list[str] = []
    if not consumer_receipts_dir.is_dir():
        failures.append(
            f"G-E2-3: consumer receipts directory does not exist: {consumer_receipts_dir}"
        )
        return {"status": "FAIL", "failures": failures}, failures

    test_rows: list[dict[str, Any]] = []
    total_tests_passed_sum = 0
    for crate, test_name in REQUIRED_CONSUMER_TESTS:
        rel_test_src = f"crates/{crate}/tests/{test_name}.rs"
        baseline_ignores = _count_source_ignores(
            worktree, SELECTED_472004029_COMMIT, rel_test_src
        )
        commit_ignores = _count_source_ignores(worktree, code_commit, rel_test_src)
        if baseline_ignores is None or commit_ignores is None:
            failures.append(f"G-E2-3: could not inspect source ignore count for {rel_test_src}")
            baseline_ignores = baseline_ignores or 0
            commit_ignores = commit_ignores or 0

        rec_path, loc_err = _locate_consumer_receipt(consumer_receipts_dir, crate, test_name)
        if rec_path is None:
            failures.append(f"G-E2-3: {loc_err}")
            test_rows.append(
                {
                    "crate": crate,
                    "test_binary": test_name,
                    "passed_gate": False,
                    "error": loc_err,
                }
            )
            continue

        rec = json.loads(rec_path.read_text(encoding="utf-8"))
        argv = [str(x) for x in rec.get("argv", [])] if isinstance(rec.get("argv"), list) else []
        argv_ok = _argv_matches_consumer_test(argv, crate, test_name)
        exit_ok = rec.get("exit_code") == 0
        timeout_ok = rec.get("timed_out") is False

        stdout_bytes, stdout_meta = read_stream_from_receipt(rec, rec_path, "stdout")
        stdout_text = (
            stdout_bytes.decode("utf-8", errors="replace") if stdout_bytes is not None else ""
        )
        summary_matches = TEST_RESULT_RE.findall(stdout_text)
        ignored_names = set(IGNORED_TEST_LINE_RE.findall(stdout_text))

        parsed_ok_all = bool(summary_matches) and all(m[0] == "ok" for m in summary_matches)
        n_passed = sum(int(m[1]) for m in summary_matches)
        n_failed = sum(int(m[2]) for m in summary_matches)
        n_ignored = sum(int(m[3]) for m in summary_matches)
        n_measured = sum(int(m[4]) for m in summary_matches)
        n_filtered = sum(int(m[5]) for m in summary_matches)

        allowed_ignored_names = BASELINE_ALLOWED_IGNORED_NAMES.get(test_name, set())
        newly_ignored_names = sorted(ignored_names - allowed_ignored_names)
        no_new_ignores_source = commit_ignores <= baseline_ignores
        no_new_ignores_runtime = (n_ignored <= baseline_ignores) and not newly_ignored_names

        item_failures: list[str] = []
        if not argv_ok:
            item_failures.append(f"argv does not match cargo test -p {crate} --test {test_name}")
        if not exit_ok:
            item_failures.append(f"exit_code={rec.get('exit_code')} != 0")
        if not timeout_ok:
            item_failures.append(f"timed_out={rec.get('timed_out')} != False")
        if not stdout_meta.get("found") or not stdout_meta.get("sha256_verified"):
            item_failures.append("stdout log missing or SHA-256 mismatch")
        if not parsed_ok_all:
            item_failures.append("no passing 'test result: ok.' summary line in stdout")
        if n_passed <= 0:
            item_failures.append(f"parsed passed={n_passed} <= 0")
        if n_failed != 0:
            item_failures.append(f"parsed failed={n_failed} != 0")
        if n_filtered != 0:
            item_failures.append(f"parsed filtered_out={n_filtered} != 0")
        if not no_new_ignores_source:
            item_failures.append(
                f"source #[ignore] increased from {baseline_ignores} to {commit_ignores}"
            )
        if not no_new_ignores_runtime:
            item_failures.append(
                f"newly ignored tests detected: runtime_ignored={n_ignored}, "
                f"baseline={baseline_ignores}, unexpected_names={newly_ignored_names}"
            )

        if item_failures:
            for msg in item_failures:
                failures.append(f"G-E2-3[{test_name}]: {msg}")
        else:
            total_tests_passed_sum += n_passed

        test_rows.append(
            {
                "crate": crate,
                "test_binary": test_name,
                "receipt_path": str(rec_path),
                "receipt_sha256": sha256_file(rec_path),
                "exit_code": rec.get("exit_code"),
                "timed_out": rec.get("timed_out"),
                "argv_verified": argv_ok,
                "stdout": stdout_meta,
                "parsed_passed": n_passed,
                "parsed_failed": n_failed,
                "parsed_ignored": n_ignored,
                "parsed_measured": n_measured,
                "parsed_filtered_out": n_filtered,
                "baseline_source_ignored": baseline_ignores,
                "code_commit_source_ignored": commit_ignores,
                "runtime_ignored_names": sorted(ignored_names),
                "passed_gate": len(item_failures) == 0,
                "failures": item_failures,
            }
        )

    # Verify G_E2_3_CONSTRUCTOR_WITNESS.receipt.json
    witness_path = consumer_receipts_dir / "G_E2_3_CONSTRUCTOR_WITNESS.receipt.json"
    witness_info: dict[str, Any]
    if not witness_path.is_file():
        failures.append(
            f"G-E2-3: missing required constructor witness receipt: {witness_path.name}"
        )
        witness_info = {"present": False, "passed_gate": False}
    else:
        w_failures: list[str] = []
        try:
            w_doc = json.loads(witness_path.read_text(encoding="utf-8"))
        except Exception as exc:
            w_doc = None
            w_failures.append(f"invalid JSON: {exc}")

        w_stdout_meta: dict[str, Any] | None = None
        if isinstance(w_doc, dict):
            if "exit_code" in w_doc and w_doc.get("exit_code") != 0:
                w_failures.append(f"exit_code={w_doc.get('exit_code')} != 0")
            if "timed_out" in w_doc and w_doc.get("timed_out") is not False:
                w_failures.append(f"timed_out={w_doc.get('timed_out')} != False")
            if isinstance(w_doc.get("stdout"), dict) or "stdout_path" in w_doc:
                _, w_stdout_meta = read_stream_from_receipt(w_doc, witness_path, "stdout")
                if not w_stdout_meta.get("found") or not w_stdout_meta.get("sha256_verified"):
                    w_failures.append("constructor witness stdout missing or SHA-256 mismatch")
            if str(w_doc.get("status", "")).upper() in ("FAIL", "ERROR"):
                w_failures.append(f"status={w_doc.get('status')}")
            for bool_key in ("ok", "passed", "all_passed"):
                if bool_key in w_doc and w_doc[bool_key] is False:
                    w_failures.append(f"{bool_key}=False")
        else:
            w_failures.append("constructor witness receipt must be a JSON object")

        for msg in w_failures:
            failures.append(f"G-E2-3[G_E2_3_CONSTRUCTOR_WITNESS]: {msg}")

        witness_info = {
            "present": True,
            "receipt_path": str(witness_path),
            "receipt_sha256": sha256_file(witness_path),
            "exit_code": w_doc.get("exit_code") if isinstance(w_doc, dict) else None,
            "timed_out": w_doc.get("timed_out") if isinstance(w_doc, dict) else None,
            "stdout": w_stdout_meta,
            "passed_gate": len(w_failures) == 0,
            "failures": w_failures,
        }

    gate = {
        "status": "PASS" if not failures else "FAIL",
        "required_consumer_tests_count": len(REQUIRED_CONSUMER_TESTS),
        "passed_consumer_tests_count": sum(1 for r in test_rows if r.get("passed_gate")),
        "total_individual_tests_passed": total_tests_passed_sum,
        "consumer_tests": test_rows,
        "constructor_witness": witness_info,
        "failures": failures,
    }
    return gate, failures


def _locate_feature_receipt(receipts_dir: Path, label: str) -> tuple[Path | None, str | None]:
    exact = receipts_dir / f"{label}.receipt.json"
    if exact.is_file():
        return exact, None

    matches: list[Path] = []
    for cand in sorted(receipts_dir.glob("*.receipt.json")):
        try:
            data = json.loads(cand.read_text(encoding="utf-8"))
        except Exception:
            continue
        rec_label = str(data.get("label", ""))
        if rec_label == label or cand.stem.lower() == f"{label.lower()}.receipt":
            matches.append(cand)
    if len(matches) == 1:
        return matches[0], None
    if len(matches) > 1:
        return None, f"ambiguous receipt match for {label}: {[m.name for m in matches]}"
    return None, f"missing feature build receipt for {label}"


def _argv_matches_feature_build(argv: list[str], spec: dict[str, Any]) -> bool:
    if not argv or Path(argv[0]).name != "cargo":
        return False
    joined = " ".join(argv)
    if spec["crate"] not in argv and f"--package={spec['crate']}" not in argv:
        return False
    for req_tok in spec["required_tokens"]:
        if req_tok == "--features":
            if "--features" not in joined and " -F " not in f" {joined} ":
                return False
        elif req_tok not in joined:
            return False
    for forb_tok in spec.get("forbidden_tokens", []):
        if forb_tok == "--features":
            if "--features" in joined or " -F " in f" {joined} ":
                return False
        elif forb_tok in joined:
            return False
    return True


def check_gate_4(
    worktree: Path, code_commit: str, feature_receipts_dir: Path
) -> tuple[dict[str, Any], list[str]]:
    """G-E2-4: Verify all 6 feature-matrix build receipts + lib.rs AST self-test & counts."""
    failures: list[str] = []
    if not feature_receipts_dir.is_dir():
        failures.append(
            f"G-E2-4: feature receipts directory does not exist: {feature_receipts_dir}"
        )
        return {"status": "FAIL", "failures": failures}, failures

    build_rows: list[dict[str, Any]] = []
    for spec in REQUIRED_FEATURE_BUILDS:
        label = spec["label"]
        rec_path, loc_err = _locate_feature_receipt(feature_receipts_dir, label)
        if rec_path is None:
            failures.append(f"G-E2-4: {loc_err}")
            build_rows.append({"label": label, "passed_gate": False, "error": loc_err})
            continue

        rec = json.loads(rec_path.read_text(encoding="utf-8"))
        argv = [str(x) for x in rec.get("argv", [])] if isinstance(rec.get("argv"), list) else []
        argv_ok = _argv_matches_feature_build(argv, spec)
        exit_ok = rec.get("exit_code") == 0
        timeout_ok = rec.get("timed_out") is False
        _, stdout_meta = read_stream_from_receipt(rec, rec_path, "stdout")
        _, stderr_meta = read_stream_from_receipt(rec, rec_path, "stderr")

        item_failures: list[str] = []
        if not argv_ok:
            item_failures.append(
                f"argv {argv} does not match expected crate={spec['crate']} tokens={spec['required_tokens']}"
            )
        if not exit_ok:
            item_failures.append(f"exit_code={rec.get('exit_code')} != 0")
        if not timeout_ok:
            item_failures.append(f"timed_out={rec.get('timed_out')} != False")
        if not stdout_meta.get("found") or not stdout_meta.get("sha256_verified"):
            item_failures.append("stdout log missing or SHA-256 mismatch")
        if not stderr_meta.get("found") or not stderr_meta.get("sha256_verified"):
            item_failures.append("stderr log missing or SHA-256 mismatch")

        for msg in item_failures:
            failures.append(f"G-E2-4[{label}]: {msg}")

        build_rows.append(
            {
                "label": label,
                "expected_crate": spec["crate"],
                "receipt_path": str(rec_path),
                "receipt_sha256": sha256_file(rec_path),
                "argv": argv,
                "argv_verified": argv_ok,
                "exit_code": rec.get("exit_code"),
                "timed_out": rec.get("timed_out"),
                "stdout": stdout_meta,
                "stderr": stderr_meta,
                "passed_gate": len(item_failures) == 0,
                "failures": item_failures,
            }
        )

    # Run extract_and_verify_lib_rs_ast.py --self-test
    ast_script = Path(__file__).resolve().parent / "extract_and_verify_lib_rs_ast.py"
    lib_rs_path = worktree / "crates/rodas5p-integrators/src/lib.rs"
    ast_proc = subprocess.run(
        [
            sys.executable,
            "-B",
            str(ast_script),
            "--lib-rs",
            str(lib_rs_path),
            "--self-test",
        ],
        cwd=worktree,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
    )
    ast_parsed: dict[str, Any] | None = None
    if ast_proc.returncode != 0:
        failures.append(
            f"G-E2-4: extract_and_verify_lib_rs_ast.py --self-test exited {ast_proc.returncode}"
        )
    else:
        try:
            ast_parsed = json.loads(ast_proc.stdout)
        except Exception as exc:
            failures.append(f"G-E2-4: failed to parse AST self-test output: {exc}")

    counts_match = False
    if ast_parsed is not None:
        st = ast_parsed.get("self_test", {})
        if st.get("self_test_passed") is not True:
            failures.append("G-E2-4: lib.rs AST self_test_passed is not True")
        observed_counts = st.get("lib_rs_counts", {})
        counts_match = all(
            observed_counts.get(k) == v for k, v in EXPECTED_LIB_RS_COUNTS.items()
        )
        if not counts_match:
            failures.append(
                f"G-E2-4: lib.rs AST counts mismatch: observed={observed_counts}, "
                f"expected={EXPECTED_LIB_RS_COUNTS}"
            )

    # Also verify lib.rs on disk equals lib.rs at code_commit
    commit_lib_bytes = git_output(
        worktree, "show", f"{code_commit}:crates/rodas5p-integrators/src/lib.rs"
    )
    if sha256_bytes(commit_lib_bytes) != sha256_file(lib_rs_path):
        failures.append("G-E2-4: worktree lib.rs differs from committed lib.rs at code_commit")

    gate = {
        "status": "PASS" if not failures else "FAIL",
        "required_feature_builds_count": len(REQUIRED_FEATURE_BUILDS),
        "passed_feature_builds_count": sum(1 for r in build_rows if r.get("passed_gate")),
        "feature_matrix_builds": build_rows,
        "lib_rs_ast_self_test": {
            "exit_code": ast_proc.returncode,
            "self_test_passed": (
                ast_parsed.get("self_test", {}).get("self_test_passed")
                if ast_parsed
                else False
            ),
            "counts_match_epoch_migration_spec": counts_match,
            "lib_rs_counts": (
                ast_parsed.get("self_test", {}).get("lib_rs_counts")
                if ast_parsed
                else None
            ),
        },
        "failures": failures,
    }
    return gate, failures


def check_gate_5(
    worktree: Path, owner_doc: dict[str, Any] | None
) -> tuple[dict[str, Any], list[str]]:
    """G-E2-5: Verify strict non-conflation fields and VR2-A preservation."""
    failures: list[str] = []
    if owner_doc is None:
        failures.append("G-E2-5: owner decision document unavailable")
        return {"status": "FAIL", "failures": failures}, failures

    nc = owner_doc.get("non_conflation_clause")
    if not isinstance(nc, dict):
        failures.append("G-E2-5: missing non_conflation_clause object")
        return {"status": "FAIL", "failures": failures}, failures

    checks = {
        "semantic_equivalence_claimed_false": nc.get("semantic_equivalence_claimed") is False,
        "cost_memory_api_equivalence_claimed_false": nc.get(
            "cost_memory_api_equivalence_claimed"
        )
        is False,
        "mol_gate_resolved_by_epoch_v2_false": nc.get("mol_gate_resolved_by_epoch_v2") is False,
        "coverage_gate_resolved_by_epoch_v2_false": nc.get(
            "coverage_gate_resolved_by_epoch_v2"
        )
        is False,
        "g0_achieved_by_epoch_v2_false": nc.get("g0_achieved_by_epoch_v2") is False,
        "production_default_changed_false": nc.get("production_default_changed") is False,
        "vr2a_no_repin_preserved_true": owner_doc.get("vr2a_no_repin_preserved") is True,
        "legacy_v1_reporting_status_superseded": owner_doc.get("legacy_v1_reporting_status")
        == EXPECTED_REPORTING_STATUS,
    }

    # Independently confirm legacy guard files remain byte-identical on disk.
    for test_rel, expected_sha, _ in LEGACY_GUARDS:
        p = worktree / test_rel
        key = f"legacy_guard_untouched_{Path(test_rel).stem}"
        checks[key] = p.is_file() and sha256_file(p) == expected_sha

    for k, passed in checks.items():
        if not passed:
            failures.append(f"G-E2-5: check failed: {k}")

    gate = {
        "status": "PASS" if not failures else "FAIL",
        "non_conflation_verified": checks,
        "failures": failures,
    }
    return gate, failures


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Verify all 5 Dual-Epoch v2 pre-cutover gates (G-E2-1..G-E2-5)."
    )
    ap.add_argument("--worktree", required=True, help="Path to git worktree")
    ap.add_argument(
        "--code-commit",
        required=True,
        help="Commit 1 SHA (or HEAD after Commit 1)",
    )
    ap.add_argument(
        "--consumer-receipts-dir",
        required=True,
        help="Directory containing the 21 G-E2-3 consumer test receipts and G_E2_3_CONSTRUCTOR_WITNESS.receipt.json",
    )
    ap.add_argument(
        "--feature-receipts-dir",
        required=True,
        help="Directory containing the 6 G-E2-4 feature-matrix build receipts",
    )
    ap.add_argument(
        "--out",
        required=True,
        help="Output path for GATES_E2_VERIFICATION_RESULT.json",
    )
    args = ap.parse_args(argv)

    worktree = Path(args.worktree).resolve()
    if not worktree.is_dir():
        print(f"ERROR: worktree not found: {worktree}", file=sys.stderr)
        return 2

    rev_res = git_run(worktree, "rev-parse", "--verify", f"{args.code_commit}^{{commit}}")
    if rev_res.returncode != 0:
        print(
            f"ERROR: invalid --code-commit {args.code_commit}: {rev_res.stderr.decode().strip()}",
            file=sys.stderr,
        )
        return 2
    resolved_commit = rev_res.stdout.decode().strip()
    resolved_tree = git_output(worktree, "rev-parse", f"{resolved_commit}^{{tree}}").decode().strip()

    g1, owner_doc, f1 = check_gate_1(worktree, resolved_commit)
    g2, f2 = check_gate_2(worktree, resolved_commit)
    g3, f3 = check_gate_3(worktree, resolved_commit, Path(args.consumer_receipts_dir).resolve())
    g4, f4 = check_gate_4(worktree, resolved_commit, Path(args.feature_receipts_dir).resolve())
    g5, f5 = check_gate_5(worktree, owner_doc)

    all_failures = f1 + f2 + f3 + f4 + f5
    gates = {
        "G-E2-1": g1,
        "G-E2-2": g2,
        "G-E2-3": g3,
        "G-E2-4": g4,
        "G-E2-5": g5,
    }
    all_passed = all(g["status"] == "PASS" for g in gates.values()) and not all_failures

    result = {
        "schema": "vigilode.epoch-v2.gates-verification.v1",
        "decision_id": EXPECTED_DECISION_ID,
        "verified_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "worktree": str(worktree),
        "code_commit_arg": args.code_commit,
        "code_commit": resolved_commit,
        "code_tree": resolved_tree,
        "consumer_receipts_dir": str(Path(args.consumer_receipts_dir).resolve()),
        "feature_receipts_dir": str(Path(args.feature_receipts_dir).resolve()),
        "all_five_gates_passed": all_passed,
        "gate_statuses": {k: v["status"] for k, v in gates.items()},
        "failure_count": len(all_failures),
        "failure_reasons": all_failures,
        "gates": gates,
    }

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")

    summary = {
        "all_five_gates_passed": all_passed,
        "code_commit": resolved_commit,
        "code_tree": resolved_tree,
        "gate_statuses": result["gate_statuses"],
        "failure_count": len(all_failures),
        "out": str(out_path),
    }
    print(json.dumps(summary, indent=2))
    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
