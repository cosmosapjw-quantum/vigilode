#!/usr/bin/env python3
"""Epoch v3 pre-cutover gate verifier (G-E3-1..G-E3-6) and two-commit cutover materializer.

Enforces strict two-commit separation for owner decision OD-REL-EPOCH-V3-20261207
(promotion opening OD-EPOCH-V3-MASS-DEFAULT-OPEN-20261209, scope ["crates/vigilode/src/solve.rs"],
minimal pin replacement policy Q3(b)):
  1. --verify-precutover: checks G-E3-1..G-E3-6 fail-closed on Commit 1
     (CODE_AND_GATES_BASELINE_COMMIT) and prints/writes G_E3_PRECUTOVER_SUMMARY.json.
  2. --materialize-cutover: refuses unless --verify-precutover passes live on exact
     clean HEAD == Commit 1, then materializes Commit 2 cutover artifacts:
       - research/epoch_v3_mass_fast_20261209/G_E3_PRECUTOVER_SUMMARY.json
       - research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json
       - crates/rodas5p-integrators/tests/epoch_v3_source_baseline_contracts.rs
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

OWNER_DECISION_ID = "OD-REL-EPOCH-V3-20261207"
PROMOTION_OPENING_ID = "OD-EPOCH-V3-MASS-DEFAULT-OPEN-20261209"
LEGACY_V1_COMMIT = "9daf78fdb5e76db0b5ecb522c0fef86b3027e01f"
FULL_GATE_COMMIT = "472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a"
EPOCH_V2_BASELINE_COMMIT = "dc938dd74c22eb995dab5eafa1d4df2baf833a08"
LEGACY_V1_STATUS_POST_CUTOVER = (
    "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206"
)
LEGACY_V2_STATUS_POST_CUTOVER = (
    "HISTORICAL_EPOCH_V2_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V3_20261207"
)

SCOPE_FILES = ("crates/vigilode/src/solve.rs",)
LIB_RS_REL = "crates/rodas5p-integrators/src/lib.rs"

OWNER_DECISION_REL = "research/epoch_v3_mass_fast_20261209/OWNER_DECISION_G_E3_1.json"
G_MF_6_AUDIT_REL = "research/epoch_v3_mass_fast_20261209/G_MF_6_GOLDEN_DIFF_AUDIT.json"
EPOCH_V2_BASELINE_REL = (
    "research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json"
)
EPOCH_V2_LIB_MANIFEST_REL = (
    "research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json"
)
EPOCH_V2_ARTIFACTS = (
    EPOCH_V2_BASELINE_REL,
    EPOCH_V2_LIB_MANIFEST_REL,
    "research/vigilode_release/20261206_owner_decisions/source_pins/OWNER_DECISION_G_E2_1.json",
    "crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs",
    "crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs",
    "research/vigilode_release/20261206_owner_decisions/BASELINE_IDENTITY.json",
    "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py",
)
FROZEN_VR1B_BASELINE_REL = "research/referee_loop_20261207/data/vr1b_lineage_probe.jsonl"

CUTOVER_SUMMARY_REL = "research/epoch_v3_mass_fast_20261209/G_E3_PRECUTOVER_SUMMARY.json"
CUTOVER_BASELINE_REL = "research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json"
CUTOVER_TEST_REL = "crates/rodas5p-integrators/tests/epoch_v3_source_baseline_contracts.rs"
CUTOVER_ONLY_FILES = (
    CUTOVER_BASELINE_REL,
    CUTOVER_TEST_REL,
)

LEGACY_G3_H2_PINS = {
    "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs": {
        "epoch_v1_sha256": "d4205e029680c4cb8a9b68a2b3339f36299463e750363a0d7183b4af8a7f1c46",
        "epoch_v1_bytes": 79012,
        "epoch_v1_git_blob_sha1": "77194b8c6feb4de14ffef75e8268bdae5abf5970",
        "snapshot": "research/vigilode_release/20261206_frg/source_pins/original_tests/ppsw1_6b_contracts.rs",
    },
    "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs": {
        "epoch_v1_sha256": "a1d6dc6d8e604dfab0444c85bea557a74232548a51b46ac9dd0211a6a8f0188e",
        "epoch_v1_bytes": 42085,
        "epoch_v1_git_blob_sha1": "d3e76dd93ea6594a1f0500db8b96b1d4871cd463",
        "snapshot": "research/vigilode_release/20261206_frg/source_pins/original_tests/ptsw2b_contracts.rs",
    },
}

# (crate_name, test_binary, baseline_preexisting_ignored_count, source_rel_path)
REQUIRED_G_E3_3_BINARIES: tuple[tuple[str, str, int, str], ...] = (
    ("rodas5p-core", "core_contracts", 0, "crates/rodas5p-core/tests/core_contracts.rs"),
    ("rodas5p-core", "allocation_contracts", 0, "crates/rodas5p-core/tests/allocation_contracts.rs"),
    ("rodas5p-integrators", "frg_attempt_contract", 0, "crates/rodas5p-integrators/tests/frg_attempt_contract.rs"),
    ("rodas5p-integrators", "sp01_dupfix_adoption", 1, "crates/rodas5p-integrators/tests/sp01_dupfix_adoption.rs"),
    ("rodas5p-integrators", "sequential_estimate_failure_contracts", 0, "crates/rodas5p-integrators/tests/sequential_estimate_failure_contracts.rs"),
    ("rodas5p-integrators", "inner_forcing_resolution_contracts", 0, "crates/rodas5p-integrators/tests/inner_forcing_resolution_contracts.rs"),
    ("rodas5p-integrators", "rnext07_model_epoch", 0, "crates/rodas5p-integrators/tests/rnext07_model_epoch.rs"),
    ("rodas5p-integrators", "generic_problem_contracts", 0, "crates/rodas5p-integrators/tests/generic_problem_contracts.rs"),
    ("rodas5p-integrators", "frg_guard_contract", 0, "crates/rodas5p-integrators/tests/frg_guard_contract.rs"),
    ("rodas5p-integrators", "a1_homotopy_counter_reconciliation", 0, "crates/rodas5p-integrators/tests/a1_homotopy_counter_reconciliation.rs"),
    ("rodas5p-integrators", "adaptive_rodas_contracts", 0, "crates/rodas5p-integrators/tests/adaptive_rodas_contracts.rs"),
    ("rodas5p-integrators", "clipped_controller_contracts", 0, "crates/rodas5p-integrators/tests/clipped_controller_contracts.rs"),
    ("rodas5p-integrators", "r2_workspace_contracts", 0, "crates/rodas5p-integrators/tests/r2_workspace_contracts.rs"),
    ("rodas5p-integrators", "mf_adaptive_shipped_bits", 0, "crates/rodas5p-integrators/tests/mf_adaptive_shipped_bits.rs"),
    ("rodas5p-integrators", "mf_adaptive_contracts", 0, "crates/rodas5p-integrators/tests/mf_adaptive_contracts.rs"),
    ("rodas5p-integrators", "current_w_projection_contracts", 0, "crates/rodas5p-integrators/tests/current_w_projection_contracts.rs"),
    ("rodas5p-integrators", "current_w_v2_contracts", 0, "crates/rodas5p-integrators/tests/current_w_v2_contracts.rs"),
    ("rodas5p-integrators", "uc_mf_preconditioner_slot_contracts", 0, "crates/rodas5p-integrators/tests/uc_mf_preconditioner_slot_contracts.rs"),
    ("rodas5p-integrators", "g1_physical_krylov_contracts", 0, "crates/rodas5p-integrators/tests/g1_physical_krylov_contracts.rs"),
    ("rodas5p-integrators", "s04_defect_contracts", 0, "crates/rodas5p-integrators/tests/s04_defect_contracts.rs"),
    ("rodas5p-integrators", "g3_consumer_and_fastlane_contracts", 0, "crates/rodas5p-integrators/tests/g3_consumer_and_fastlane_contracts.rs"),
    ("rodas5p-integrators", "epoch_v2_constructor_delta_contracts", 0, "crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs"),
    ("rodas5p-integrators", "alg01_coupled_stage_target", 4, "crates/rodas5p-integrators/tests/alg01_coupled_stage_target.rs"),
    ("rodas5p-integrators", "alg04_alg06", 2, "crates/rodas5p-integrators/tests/alg04_alg06.rs"),
    ("vigilode", "epoch_v3_mass_default_witness", 0, "crates/vigilode/tests/epoch_v3_mass_default_witness.rs"),
    ("vigilode", "default_path_golden", 0, "crates/vigilode/tests/default_path_golden.rs"),
    ("vigilode", "p0_contracts", 0, "crates/vigilode/tests/p0_contracts.rs"),
    ("vigilode", "mass_fast_contracts", 0, "crates/vigilode/tests/mass_fast_contracts.rs"),
    ("vigilode", "capabilities_contracts", 0, "crates/vigilode/tests/capabilities_contracts.rs"),
    ("vigilode", "rl_n2_registered_variants_contracts", 0, "crates/vigilode/tests/rl_n2_registered_variants_contracts.rs"),
    ("vigilode", "unified_frontend_contracts", 0, "crates/vigilode/tests/unified_frontend_contracts.rs"),
    ("vigilode", "api_policy_contracts", 0, "crates/vigilode/tests/api_policy_contracts.rs"),
)

REQUIRED_G_E3_4_BUILDS: tuple[dict[str, Any], ...] = (
    {"id": "rodas5p_integrators_no_default_features", "crate": "rodas5p-integrators"},
    {"id": "rodas5p_integrators_research_gates", "crate": "rodas5p-integrators"},
    {"id": "rodas5p_integrators_retro_dictionary", "crate": "rodas5p-integrators"},
    {"id": "rodas5p_integrators_polynomial_events", "crate": "rodas5p-integrators"},
    {"id": "rodas5p_integrators_all_features", "crate": "rodas5p-integrators"},
    {"id": "vigilode_all_targets", "crate": "vigilode"},
    {"id": "vigilode_polynomial_events_structured", "crate": "vigilode"},
)

EXPECTED_LIB_RS_COUNTS = {
    "total_mods": 135,
    "pub_mods": 64,
    "private_mods": 71,
    "total_pub_uses": 1065,
    "research_gates_mods": 20,
    "research_gates_pub_uses": 187,
}

EXPECTED_VR1B_S_COLUMNS = 790640
EXPECTED_VR1B_S_JVPS = 830174

TEST_RESULT_RE = re.compile(
    r"test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+"
    r"(\d+)\s+ignored;\s+(\d+)\s+measured;\s+(\d+)\s+filtered out"
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_ast_module(repo: Path) -> Any:
    mod_path = (
        repo
        / "research/vigilode_release/20261206_owner_decisions/source_pins/extract_lib_rs_ast_manifest.py"
    )
    spec = importlib.util.spec_from_file_location("extract_lib_rs_ast_manifest", mod_path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load AST extractor module at {mod_path}")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def git_bytes(repo: Path, *argv: str) -> bytes:
    return subprocess.check_output(["git", *argv], cwd=repo, stderr=subprocess.PIPE)


def git_text(repo: Path, *argv: str) -> str:
    return git_bytes(repo, *argv).decode("utf-8")


def git_is_ancestor(repo: Path, ancestor: str, descendant: str) -> bool:
    proc = subprocess.run(
        ["git", "merge-base", "--is-ancestor", ancestor, descendant],
        cwd=repo,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return proc.returncode == 0


def git_path_exists_in_commit(repo: Path, commit: str, rel_path: str) -> bool:
    proc = subprocess.run(
        ["git", "cat-file", "-e", f"{commit}:{rel_path}"],
        cwd=repo,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    return proc.returncode == 0


def resolve_commit(repo: Path, ref: str) -> tuple[str, str]:
    commit_sha = git_text(repo, "rev-parse", "--verify", f"{ref}^{{commit}}").strip()
    tree_sha = git_text(repo, "rev-parse", "--verify", f"{commit_sha}^{{tree}}").strip()
    return commit_sha, tree_sha


def load_receipt_by_label(gate_dir: Path, label: str) -> tuple[Path | None, dict[str, Any] | None]:
    p = gate_dir / f"{label}.receipt.json"
    if not p.is_file():
        return None, None
    return p, json.loads(p.read_text(encoding="utf-8"))


def resolve_log_text(
    receipt: dict[str, Any],
    path_key: str,
    sha_key: str,
    repo: Path,
) -> tuple[str | None, str | None]:
    raw_path = receipt.get(path_key)
    if not isinstance(raw_path, str) or not raw_path:
        return None, f"missing {path_key}"
    p = repo / raw_path
    if not p.is_file():
        return None, f"log file not found: {raw_path}"
    data = p.read_bytes()
    exp_sha = receipt.get(sha_key)
    if isinstance(exp_sha, str) and sha256_bytes(data) != exp_sha:
        return None, f"SHA-256 mismatch for {raw_path}"
    return data.decode("utf-8", errors="replace"), None


def verify_env_discipline(receipt: dict[str, Any], require_locked: bool = True) -> list[str]:
    errs: list[str] = []
    env = receipt.get("env", {})
    if env.get("CARGO_NET_OFFLINE") != "true":
        errs.append("CARGO_NET_OFFLINE != 'true'")
    if env.get("CARGO_BUILD_JOBS") != "2":
        errs.append("CARGO_BUILD_JOBS != '2'")
    if env.get("RUST_TEST_THREADS") != "1":
        errs.append("RUST_TEST_THREADS != '1'")
    if env.get("RAYON_NUM_THREADS") != "1":
        errs.append("RAYON_NUM_THREADS != '1'")
    argv = [str(x) for x in receipt.get("argv", [])]
    if require_locked and "--locked" not in argv:
        errs.append("missing --locked flag")
    if receipt.get("timed_out") is True:
        errs.append("timed_out=true")
    return errs


def verify_g_e3_1(repo: Path, commit1_sha: str) -> dict[str, Any]:
    errors: list[str] = []
    od_path = repo / OWNER_DECISION_REL
    if not od_path.is_file():
        return {"gate_id": "G-E3-1", "status": "FAIL", "errors": [f"Missing {OWNER_DECISION_REL}"]}
    od = json.loads(od_path.read_text(encoding="utf-8"))

    if not git_path_exists_in_commit(repo, commit1_sha, OWNER_DECISION_REL):
        errors.append(f"{OWNER_DECISION_REL} not committed in commit1 {commit1_sha}")
    else:
        od_c1 = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
        if od_c1 != od:
            errors.append(f"{OWNER_DECISION_REL} in worktree differs from commit1 {commit1_sha}")

    if od.get("owner_decision_id") != OWNER_DECISION_ID:
        errors.append(f"owner_decision_id={od.get('owner_decision_id')!r} != {OWNER_DECISION_ID!r}")
    if od.get("promotion_opening_decision_id") != PROMOTION_OPENING_ID:
        errors.append(f"promotion_opening_decision_id mismatch")
    if od.get("selected_option") != "NONDESTRUCTIVE_SUCCESSOR_EPOCH_V3":
        errors.append(f"selected_option={od.get('selected_option')!r}")
    if od.get("pin_policy") != "MINIMAL_SCOPE_REPLACEMENT_Q3B":
        errors.append(f"pin_policy={od.get('pin_policy')!r}")
    if od.get("supersedes_epoch") != "OD-REL-EPOCH-V2-20261206":
        errors.append(f"supersedes_epoch={od.get('supersedes_epoch')!r}")
    if od.get("scope") != list(SCOPE_FILES):
        errors.append(f"scope={od.get('scope')!r} != {list(SCOPE_FILES)!r}")

    proto = od.get("two_commit_separation_protocol")
    if not isinstance(proto, dict) or proto.get("mandatory") is not True:
        errors.append("two_commit_separation_protocol.mandatory must be true")

    v2 = json.loads(git_text(repo, "show", f"{commit1_sha}:{EPOCH_V2_BASELINE_REL}"))
    v2_delta_map = {e["path"]: e for e in v2["crates_delta_since_472004029"]}

    ack_list = od.get("acknowledged_non_equivalences", [])
    ack_by_path = {e["path"]: e for e in ack_list if isinstance(e, dict) and isinstance(e.get("path"), str)}
    for rel in SCOPE_FILES:
        entry = ack_by_path.get(rel)
        if entry is None:
            errors.append(f"Missing acknowledged_non_equivalences entry for {rel}")
            continue
        if entry.get("acknowledged") is not True:
            errors.append(f"{rel} is not acknowledged (acknowledged={entry.get('acknowledged')!r})")
        if not isinstance(entry.get("owner_acknowledgement_verbatim"), str) or not entry["owner_acknowledgement_verbatim"].strip():
            errors.append(f"Missing owner_acknowledgement_verbatim for {rel}")
        if not isinstance(entry.get("owner_acknowledgement_date"), str) or not entry["owner_acknowledgement_date"].strip():
            errors.append(f"Missing owner_acknowledgement_date for {rel}")
        if not isinstance(entry.get("disclosures"), list) or len(entry["disclosures"]) < 4:
            errors.append(f"Insufficient disclosures for {rel}")
        c1_bytes = git_bytes(repo, "show", f"{commit1_sha}:{rel}")
        c1_sha = sha256_bytes(c1_bytes)
        c1_blob = git_text(repo, "rev-parse", f"{commit1_sha}:{rel}").strip()
        if entry.get("current_sha256") != c1_sha:
            errors.append(f"{rel} current_sha256 mismatch: decision={entry.get('current_sha256')} != commit1={c1_sha}")
        if entry.get("current_git_blob_sha1") != c1_blob:
            errors.append(f"{rel} current_git_blob_sha1 mismatch")
        if entry.get("v2_sha256") != v2_delta_map[rel]["sha256"]:
            errors.append(f"{rel} v2_sha256 mismatch vs Epoch v2 pin")

    premature_c1 = [p for p in CUTOVER_ONLY_FILES if git_path_exists_in_commit(repo, commit1_sha, p)]
    if premature_c1:
        errors.append(f"Two-commit separation violated: cutover files already in Commit 1: {premature_c1}")

    return {
        "gate_id": "G-E3-1",
        "status": "PASS" if not errors else "FAIL",
        "owner_decision_id": od.get("owner_decision_id"),
        "scope": od.get("scope"),
        "acknowledged_count": sum(1 for p in SCOPE_FILES if ack_by_path.get(p, {}).get("acknowledged") is True),
        "owner_acknowledgement_verbatim": ack_by_path.get(SCOPE_FILES[0], {}).get("owner_acknowledgement_verbatim"),
        "owner_acknowledgement_date": ack_by_path.get(SCOPE_FILES[0], {}).get("owner_acknowledgement_date"),
        "premature_cutover_files_in_commit1": premature_c1,
        "errors": errors,
    }


def verify_g_e3_2(repo: Path, commit1_sha: str, gate_dir: Path) -> dict[str, Any]:
    errors: list[str] = []

    anc_v1_fg = git_is_ancestor(repo, LEGACY_V1_COMMIT, FULL_GATE_COMMIT)
    anc_fg_v2 = git_is_ancestor(repo, FULL_GATE_COMMIT, EPOCH_V2_BASELINE_COMMIT)
    anc_v2_c1 = git_is_ancestor(repo, EPOCH_V2_BASELINE_COMMIT, commit1_sha)
    if not anc_v1_fg:
        errors.append(f"{LEGACY_V1_COMMIT} is not an ancestor of {FULL_GATE_COMMIT}")
    if not anc_fg_v2:
        errors.append(f"{FULL_GATE_COMMIT} is not an ancestor of {EPOCH_V2_BASELINE_COMMIT}")
    if not anc_v2_c1:
        errors.append(f"{EPOCH_V2_BASELINE_COMMIT} is not an ancestor of {commit1_sha}")

    # Verify all Epoch v2 artifacts untouched vs Epoch v2 cutover / worktree
    v2_doc = json.loads(git_text(repo, "show", f"{commit1_sha}:{EPOCH_V2_BASELINE_REL}"))
    # Check Epoch v2 artifacts are untouched relative to HEAD^ or Epoch v2 cutover commit
    v2_cutover_sha = git_text(
        repo, "log", "-n", "1", "--format=%H", "--", EPOCH_V2_BASELINE_REL
    ).strip()
    epoch_v2_artifacts_intact = True
    for rel in EPOCH_V2_ARTIFACTS:
        if not git_path_exists_in_commit(repo, commit1_sha, rel):
            errors.append(f"Epoch v2 artifact missing in commit1: {rel}")
            epoch_v2_artifacts_intact = False
            continue
        cur_b = git_bytes(repo, "show", f"{commit1_sha}:{rel}")
        orig_b = git_bytes(repo, "show", f"{v2_cutover_sha}:{rel}")
        if cur_b != orig_b:
            errors.append(f"Epoch v2 artifact mutated in commit1: {rel}")
            epoch_v2_artifacts_intact = False

    # Verify all 16 Epoch v1 lineage files match Epoch v2 pins byte-for-byte
    lineage_checked = 0
    for item in v2_doc["epoch_v1_lineage_files"]:
        rel = item["path"]
        data = git_bytes(repo, "show", f"{commit1_sha}:{rel}")
        blob = git_text(repo, "rev-parse", f"{commit1_sha}:{rel}").strip()
        if sha256_bytes(data) != item["sha256"] or len(data) != item["bytes"] or blob != item["git_blob_sha1"]:
            errors.append(f"Epoch v1 lineage file mutated in commit1: {rel}")
        lineage_checked += 1

    # Verify all 104 crates_delta_since_472004029 files: 103 outside scope byte-identical, only scope differs
    updated_delta: list[dict[str, Any]] = []
    unchanged_delta_count = 0
    changed_delta_paths: list[str] = []
    for item in v2_doc["crates_delta_since_472004029"]:
        rel = item["path"]
        deleted = bool(item.get("deleted", False))
        if deleted:
            if git_path_exists_in_commit(repo, commit1_sha, rel):
                errors.append(f"Previously deleted delta file reappeared: {rel}")
            updated_delta.append(dict(item))
            unchanged_delta_count += 1
            continue
        data = git_bytes(repo, "show", f"{commit1_sha}:{rel}")
        blob = git_text(repo, "rev-parse", f"{commit1_sha}:{rel}").strip()
        sha = sha256_bytes(data)
        if rel in SCOPE_FILES:
            if sha == item["sha256"]:
                errors.append(f"Declared scope file {rel} did not change from Epoch v2")
            changed_delta_paths.append(rel)
            updated_delta.append(
                {
                    "path": rel,
                    "git_status": item.get("git_status", "M"),
                    "deleted": False,
                    "git_blob_sha1": blob,
                    "sha256": sha,
                    "bytes": len(data),
                    "epoch_v2_git_blob_sha1": item["git_blob_sha1"],
                    "epoch_v2_sha256": item["sha256"],
                    "epoch_v2_bytes": item["bytes"],
                    "replaced_in_epoch_v3": True,
                }
            )
        else:
            if sha != item["sha256"] or len(data) != item["bytes"] or blob != item["git_blob_sha1"]:
                errors.append(f"Out-of-scope Epoch v2 pinned file mutated in commit1: {rel}")
            else:
                unchanged_delta_count += 1
            updated_delta.append(dict(item))

    # Verify legacy g3/h2 originals & preserved snapshots
    g3_h2_checks: dict[str, Any] = {}
    for rel, spec in LEGACY_G3_H2_PINS.items():
        c1_bytes = git_bytes(repo, "show", f"{commit1_sha}:{rel}")
        c1_sha = sha256_bytes(c1_bytes)
        snap_bytes = git_bytes(repo, "show", f"{commit1_sha}:{spec['snapshot']}")
        snap_ok = sha256_bytes(snap_bytes) == spec["epoch_v1_sha256"]
        c1_ok = c1_sha == spec["epoch_v1_sha256"] and len(c1_bytes) == spec["epoch_v1_bytes"]
        if not c1_ok:
            errors.append(f"Legacy guard file {rel} mutated in commit1")
        if not snap_ok:
            errors.append(f"Preserved snapshot {spec['snapshot']} mutated in commit1")
        g3_h2_checks[rel] = {
            "epoch_v1_sha256": spec["epoch_v1_sha256"],
            "commit1_sha256": c1_sha,
            "byte_identical_to_v1": c1_ok,
            "preserved_snapshot_matches": snap_ok,
        }

    # Check immutable pins receipt (60/60) and preserved g3/h2 FAIL receipts (exit 101)
    _, pin_rcpt = load_receipt_by_label(gate_dir, "G_E3_2_IMMUTABLE_PINS")
    if pin_rcpt is None or pin_rcpt.get("exit_code") != 0:
        errors.append("Missing or failed G_E3_2_IMMUTABLE_PINS receipt")
    else:
        pin_out, err = resolve_log_text(pin_rcpt, "stdout_path", "stdout_sha256", repo)
        if err or pin_out is None:
            errors.append(f"G_E3_2_IMMUTABLE_PINS log error: {err}")
        else:
            pin_j = json.loads(pin_out)
            if pin_j.get("all_match") is not True or pin_j.get("total_checked_unique_files") != 60 or pin_j.get("mismatch_count") != 0:
                errors.append(f"Immutable pins receipt not 60/60 PASS: {pin_j}")

    for lbl in ("G_E3_2_LEGACY_G3_FAIL_PRESERVED", "G_E3_2_LEGACY_H2_FAIL_PRESERVED"):
        _, r = load_receipt_by_label(gate_dir, lbl)
        if r is None or r.get("exit_code") != 101:
            errors.append(f"Missing or non-101 {lbl} receipt")
        else:
            errors.extend(f"{lbl}: {e}" for e in verify_env_discipline(r))

    return {
        "gate_id": "G-E3-2",
        "status": "PASS" if not errors else "FAIL",
        "ancestry_v1_to_472004029": anc_v1_fg,
        "ancestry_472004029_to_epoch_v2": anc_fg_v2,
        "ancestry_epoch_v2_to_commit1": anc_v2_c1,
        "epoch_v2_artifacts_intact": epoch_v2_artifacts_intact,
        "epoch_v1_lineage_verified_count": lineage_checked,
        "epoch_v2_delta_unchanged_count": unchanged_delta_count,
        "epoch_v2_delta_replaced_paths": changed_delta_paths,
        "legacy_g3_h2_checks": g3_h2_checks,
        "epoch_v3_delta_entries": updated_delta,
        "errors": errors,
    }


def verify_g_e3_3(repo: Path, commit1_sha: str, gate_dir: Path) -> dict[str, Any]:
    errors: list[str] = []
    binary_results: list[dict[str, Any]] = []
    constructor_delta_payloads: list[dict[str, Any]] = []

    for crate_name, test_binary, baseline_ignored, source_rel in REQUIRED_G_E3_3_BINARIES:
        source_ignore_count: int | None = None
        if not git_path_exists_in_commit(repo, commit1_sha, source_rel):
            errors.append(f"Required test source missing in commit1: {source_rel}")
        else:
            src_text = git_text(repo, "show", f"{commit1_sha}:{source_rel}")
            source_ignore_count = len(re.findall(r"#\s*\[\s*ignore\b", src_text))
            if source_ignore_count > baseline_ignored:
                errors.append(
                    f"Newly ignored test attribute in {source_rel}: {source_ignore_count} > {baseline_ignored}"
                )

        rcpt_path, rcpt = load_receipt_by_label(gate_dir, f"G_E3_3_{test_binary}")
        if rcpt is None or rcpt_path is None:
            errors.append(f"Missing receipt for {crate_name}::{test_binary}")
            binary_results.append({"crate": crate_name, "test_binary": test_binary, "status": "FAIL", "reason": "missing_receipt"})
            continue

        bin_errors = verify_env_discipline(rcpt, require_locked=True)
        if rcpt.get("exit_code") != 0:
            bin_errors.append(f"exit_code={rcpt.get('exit_code')}")

        stdout_text, err_out = resolve_log_text(rcpt, "stdout_path", "stdout_sha256", repo)
        if err_out or stdout_text is None:
            bin_errors.append(err_out or "missing stdout")
            stdout_text = ""

        matches = TEST_RESULT_RE.findall(stdout_text)
        total_passed = sum(int(m[1]) for m in matches)
        total_failed = sum(int(m[2]) for m in matches)
        total_ignored = sum(int(m[3]) for m in matches)
        total_filtered = sum(int(m[5]) for m in matches)
        all_ok_lines = bool(matches) and all(m[0] == "ok" for m in matches)

        if not matches:
            bin_errors.append("no Rust 'test result:' line")
        if not all_ok_lines:
            bin_errors.append("non-ok test result")
        if total_passed <= 0:
            bin_errors.append("0 passed tests")
        if total_failed != 0:
            bin_errors.append(f"{total_failed} failed")
        if total_filtered != 0:
            bin_errors.append(f"{total_filtered} filtered out")
        newly_ignored = max(0, total_ignored - baseline_ignored)
        if newly_ignored > 0:
            bin_errors.append(f"{newly_ignored} newly ignored ({total_ignored} > {baseline_ignored})")

        if test_binary == "epoch_v2_constructor_delta_contracts":
            for line in stdout_text.splitlines():
                if "EPOCH_V2_CONSTRUCTOR_DELTA " in line:
                    constructor_delta_payloads.append(json.loads(line.split("EPOCH_V2_CONSTRUCTOR_DELTA ", 1)[1].strip()))
            phases = {p.get("phase"): p for p in constructor_delta_payloads}
            if "constructor_new" not in phases or "prewarmed_shipped_hot_loop" not in phases:
                bin_errors.append("missing EPOCH_V2_CONSTRUCTOR_DELTA JSON witness payloads")
            elif phases["prewarmed_shipped_hot_loop"].get("hot_loop_alloc_count") != 0:
                bin_errors.append("prewarmed_shipped_hot_loop hot_loop_alloc_count != 0")

        if bin_errors:
            errors.extend(f"{crate_name}::{test_binary}: {e}" for e in bin_errors)
        binary_results.append(
            {
                "crate": crate_name,
                "test_binary": test_binary,
                "passed": total_passed,
                "failed": total_failed,
                "ignored": total_ignored,
                "baseline_ignored": baseline_ignored,
                "newly_ignored": newly_ignored,
                "source_ignore_attr_count": source_ignore_count,
                "status": "PASS" if not bin_errors else "FAIL",
                "errors": bin_errors,
            }
        )

    # Check expected-red Epoch v2 sentinel receipt: must exit 101 and fail ONLY on crates/vigilode/src/solve.rs
    _, v2_red = load_receipt_by_label(gate_dir, "G_E3_3_EPOCH_V2_BASELINE_EXPECTED_RED")
    v2_sentinel_ok = False
    v2_sentinel_detail = ""
    if v2_red is None:
        errors.append("Missing G_E3_3_EPOCH_V2_BASELINE_EXPECTED_RED receipt")
    else:
        v2_errs = verify_env_discipline(v2_red, require_locked=True)
        if v2_red.get("exit_code") != 101:
            v2_errs.append(f"expected exit 101, got {v2_red.get('exit_code')}")
        v2_out, err = resolve_log_text(v2_red, "stdout_path", "stdout_sha256", repo)
        if err or v2_out is None:
            v2_errs.append(err or "missing stdout")
        else:
            m = TEST_RESULT_RE.findall(v2_out)
            if not m or (int(m[0][1]), int(m[0][2])) != (2, 1):
                v2_errs.append(f"expected 2 passed; 1 failed, got {m}")
            if "crates/vigilode/src/solve.rs" not in v2_out:
                v2_errs.append("epoch_v2_source_baseline_contracts did not cite crates/vigilode/src/solve.rs")
        if v2_errs:
            errors.extend(f"epoch_v2_expected_red: {e}" for e in v2_errs)
            v2_sentinel_detail = "; ".join(v2_errs)
        else:
            v2_sentinel_ok = True
            v2_sentinel_detail = "EXPECTED_RED_PENDING_EPOCH_V3_CUTOVER (2 passed, 1 failed solely on crates/vigilode/src/solve.rs)"

    passed_binaries = sum(1 for r in binary_results if r["status"] == "PASS")
    return {
        "gate_id": "G-E3-3",
        "status": "PASS" if not errors and passed_binaries == len(REQUIRED_G_E3_3_BINARIES) else "FAIL",
        "required_binary_count": len(REQUIRED_G_E3_3_BINARIES),
        "passed_binary_count": passed_binaries,
        "epoch_v2_expected_red_verified": v2_sentinel_ok,
        "epoch_v2_expected_red_detail": v2_sentinel_detail,
        "binaries": binary_results,
        "errors": errors,
    }


def verify_g_e3_4(repo: Path, commit1_sha: str, gate_dir: Path, ast_mod: Any) -> dict[str, Any]:
    errors: list[str] = []
    build_results: list[dict[str, Any]] = []

    # Check toolchain receipts verify rustc/cargo 1.94.1
    for lbl, prefix in (("G_E3_0_TOOLCHAIN_RUSTC", "rustc 1.94.1"), ("G_E3_0_TOOLCHAIN_CARGO", "cargo 1.94.1")):
        _, r = load_receipt_by_label(gate_dir, lbl)
        if r is None or r.get("exit_code") != 0:
            errors.append(f"Missing or failed {lbl}")
        else:
            txt, err = resolve_log_text(r, "stdout_path", "stdout_sha256", repo)
            if err or txt is None or not txt.strip().startswith(prefix):
                errors.append(f"{lbl} did not verify {prefix}: {txt!r}")

    for spec in REQUIRED_G_E3_4_BUILDS:
        lbl = f"G_E3_4_{spec['id']}"
        _, rcpt = load_receipt_by_label(gate_dir, lbl)
        if rcpt is None:
            errors.append(f"Missing build receipt {lbl}")
            build_results.append({"id": spec["id"], "status": "FAIL", "reason": "missing_receipt"})
            continue
        b_errs = verify_env_discipline(rcpt, require_locked=True)
        if rcpt.get("exit_code") != 0:
            b_errs.append(f"exit_code={rcpt.get('exit_code')}")
        if b_errs:
            errors.extend(f"{spec['id']}: {e}" for e in b_errs)
        build_results.append({"id": spec["id"], "crate": spec["crate"], "status": "PASS" if not b_errs else "FAIL", "errors": b_errs})

    # Live parse of Commit 1 src/lib.rs vs untouched Epoch-v2 LIB_RS_SYMBOL_EXPORT_MANIFEST.json
    c1_lib_bytes = git_bytes(repo, "show", f"{commit1_sha}:{LIB_RS_REL}")
    live_manifest = ast_mod.build_manifest(c1_lib_bytes, LIB_RS_REL)
    v2_manifest = json.loads(git_text(repo, "show", f"{commit1_sha}:{EPOCH_V2_LIB_MANIFEST_REL}"))
    if live_manifest["raw_sha256"] != v2_manifest["raw_sha256"]:
        errors.append("src/lib.rs raw_sha256 changed from Epoch v2 (S2 not in scope)")
    if live_manifest["canonical_items_sha256"] != v2_manifest["canonical_items_sha256"]:
        errors.append("src/lib.rs canonical_items_sha256 changed from Epoch v2")
    for k, exp in EXPECTED_LIB_RS_COUNTS.items():
        if live_manifest["summary"].get(k) != exp:
            errors.append(f"lib.rs AST count {k}={live_manifest['summary'].get(k)} != {exp}")

    st_path = gate_dir / "LIB_RS_AST_SELF_TEST.json"
    if not st_path.is_file():
        errors.append("Missing LIB_RS_AST_SELF_TEST.json")
    else:
        st_doc = json.loads(st_path.read_text(encoding="utf-8"))
        if st_doc.get("all_controls_passed") is not True:
            errors.append("AST self-test all_controls_passed != true")
        if st_doc.get("baseline_raw_sha256") != live_manifest["raw_sha256"]:
            errors.append("AST self-test baseline_raw_sha256 mismatch")
        if st_doc.get("baseline_canonical_items_sha256") != live_manifest["canonical_items_sha256"]:
            errors.append("AST self-test baseline_canonical_items_sha256 mismatch")

    passed_builds = sum(1 for b in build_results if b["status"] == "PASS")
    return {
        "gate_id": "G-E3-4",
        "status": "PASS" if not errors and passed_builds == len(REQUIRED_G_E3_4_BUILDS) else "FAIL",
        "required_build_count": len(REQUIRED_G_E3_4_BUILDS),
        "passed_build_count": passed_builds,
        "lib_rs_unchanged_from_epoch_v2": live_manifest["raw_sha256"] == v2_manifest["raw_sha256"],
        "live_lib_rs_raw_sha256": live_manifest["raw_sha256"],
        "live_lib_rs_canonical_items_sha256": live_manifest["canonical_items_sha256"],
        "live_lib_rs_summary": live_manifest["summary"],
        "builds": build_results,
        "errors": errors,
    }


def verify_g_e3_5(repo: Path, commit1_sha: str) -> dict[str, Any]:
    errors: list[str] = []
    if not git_path_exists_in_commit(repo, commit1_sha, OWNER_DECISION_REL):
        return {"gate_id": "G-E3-5", "status": "FAIL", "errors": [f"Missing {OWNER_DECISION_REL} in Commit 1"]}
    od = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
    required_declarations = {
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": True,
        "non_mass_defaults_changed": False,
        "official_tag_or_release_created": False,
        "release_posture": "HOLD",
        "timing_authority": "diagnostic_only",
        "external_wins_substitute_for_G0": False,
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "epoch_v2_artifacts_modified": False,
        "mol_r1_closed_by_epoch_v3": False,
        "coverage_closed_by_epoch_v3": False,
        "legacy_epoch_v1_reporting_status_post_cutover": LEGACY_V1_STATUS_POST_CUTOVER,
        "legacy_epoch_v2_reporting_status_post_cutover": LEGACY_V2_STATUS_POST_CUTOVER,
    }
    observed: dict[str, Any] = {}
    for k, exp in required_declarations.items():
        val = od.get(k)
        observed[k] = val
        if val != exp:
            errors.append(f"OWNER_DECISION_G_E3_1.{k}={val!r}, expected {exp!r}")
    return {
        "gate_id": "G-E3-5",
        "status": "PASS" if not errors else "FAIL",
        "declarations": observed,
        "errors": errors,
    }


def verify_g_e3_6(repo: Path, commit1_sha: str, gate_dir: Path) -> dict[str, Any]:
    errors: list[str] = []

    # 1. Check mf_adaptive_shipped_bits receipt
    _, mf_rcpt = load_receipt_by_label(gate_dir, "G_E3_3_mf_adaptive_shipped_bits")
    mf_ok = mf_rcpt is not None and mf_rcpt.get("exit_code") == 0
    if not mf_ok:
        errors.append("mf_adaptive_shipped_bits receipt missing or failed")

    # 2. Check G-MF-6 golden diff audit (every non-mass key across all 9 golden files bit-identical)
    gmf6 = json.loads(git_text(repo, "show", f"{commit1_sha}:{G_MF_6_AUDIT_REL}"))
    if gmf6.get("pass") is not True or gmf6.get("non_declared_changed_key_count") != 0:
        errors.append("G_MF_6_GOLDEN_DIFF_AUDIT.json did not confirm 0 non-mass golden diffs")

    # 3. Check 32 VR1-B cells on arm S bit-identical to pre-edit frozen vr1b_lineage_probe.jsonl
    frozen_s: dict[tuple[str, float], dict[str, Any]] = {}
    for line in git_text(repo, "show", f"{commit1_sha}:{FROZEN_VR1B_BASELINE_REL}").splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("record") == "run" and row.get("arm") == "S":
            frozen_s[(row["case"], float(row["rtol"]))] = row
    if len(frozen_s) != 32:
        errors.append(f"Frozen VR1-B baseline has {len(frozen_s)} S rows, expected 32")

    _, vr1b_rcpt = load_receipt_by_label(gate_dir, "G_E3_6_VR1B_SHIPPED_S_32_CELLS")
    matched_cells = 0
    total_cols = 0
    total_jvps = 0
    if vr1b_rcpt is None or vr1b_rcpt.get("exit_code") != 0:
        errors.append("Missing or failed G_E3_6_VR1B_SHIPPED_S_32_CELLS receipt")
    else:
        errors.extend(f"G_E3_6_VR1B: {e}" for e in verify_env_discipline(vr1b_rcpt, require_locked=True))
        txt, err = resolve_log_text(vr1b_rcpt, "stdout_path", "stdout_sha256", repo)
        if err or txt is None:
            errors.append(f"VR1-B log error: {err}")
        else:
            live_s: dict[tuple[str, float], dict[str, Any]] = {}
            for line in txt.splitlines():
                if not line.strip():
                    continue
                row = json.loads(line)
                if row.get("record") == "run" and row.get("arm") == "S":
                    live_s[(row["case"], float(row["rtol"]))] = row
            if len(live_s) != 32:
                errors.append(f"Live VR1-B run has {len(live_s)} S rows, expected 32")
            compare_fields = (
                "ok",
                "status",
                "error",
                "accepted",
                "rejected",
                "rhs",
                "jvp",
                "jacobian_builds",
                "linear_solves",
                "linear_iterations",
                "driver_id",
                "entry_point",
            )
            for key, base_row in sorted(frozen_s.items()):
                cur_row = live_s.get(key)
                if cur_row is None:
                    errors.append(f"VR1-B missing cell {key}")
                    continue
                mismatches = [f for f in compare_fields if cur_row.get(f) != base_row.get(f)]
                if mismatches:
                    errors.append(f"VR1-B mismatch on {key}: {mismatches}")
                else:
                    matched_cells += 1
                total_cols += int(cur_row.get("linear_iterations", 0))
                total_jvps += int(cur_row.get("jvp", 0))
            if total_cols != EXPECTED_VR1B_S_COLUMNS:
                errors.append(f"VR1-B S total columns {total_cols} != {EXPECTED_VR1B_S_COLUMNS}")
            if total_jvps != EXPECTED_VR1B_S_JVPS:
                errors.append(f"VR1-B S total JVPs {total_jvps} != {EXPECTED_VR1B_S_JVPS}")

    return {
        "gate_id": "G-E3-6",
        "status": "PASS" if not errors else "FAIL",
        "mf_adaptive_shipped_bits_pass": mf_ok,
        "g_mf_6_non_mass_golden_bit_identical": gmf6.get("pass") is True and gmf6.get("non_declared_changed_key_count") == 0,
        "vr1b_s_bit_identical_cells": matched_cells,
        "vr1b_s_total_cells": 32,
        "vr1b_s_total_columns": total_cols,
        "vr1b_s_total_jvps": total_jvps,
        "errors": errors,
    }


def run_precutover_verification(repo: Path, commit1_ref: str, gate_dir: Path) -> dict[str, Any]:
    ast_mod = load_ast_module(repo)
    commit1_sha, commit1_tree = resolve_commit(repo, commit1_ref)

    g1 = verify_g_e3_1(repo, commit1_sha)
    g2 = verify_g_e3_2(repo, commit1_sha, gate_dir)
    g3 = verify_g_e3_3(repo, commit1_sha, gate_dir)
    g4 = verify_g_e3_4(repo, commit1_sha, gate_dir, ast_mod)
    g5 = verify_g_e3_5(repo, commit1_sha)
    g6 = verify_g_e3_6(repo, commit1_sha, gate_dir)

    gates = {
        "G-E3-1": g1,
        "G-E3-2": g2,
        "G-E3-3": g3,
        "G-E3-4": g4,
        "G-E3-5": g5,
        "G-E3-6": g6,
    }
    all_pass = all(g["status"] == "PASS" for g in gates.values())

    # Store compact summary (omit full 104-item delta list from summary; keep it in SELECTED_EPOCH_V3_BASELINE.json)
    g2_compact = {k: v for k, v in g2.items() if k != "epoch_v3_delta_entries"}
    gates_compact = dict(gates)
    gates_compact["G-E3-2"] = g2_compact

    return {
        "schema": "vigilode.epoch-v3.precutover-summary.v1",
        "owner_decision_id": OWNER_DECISION_ID,
        "promotion_opening_decision_id": PROMOTION_OPENING_ID,
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "repo": str(repo),
        "gate_dir": str(gate_dir),
        "commit1_sha": commit1_sha,
        "commit1_tree": commit1_tree,
        "overall_status": "PASS" if all_pass else "FAIL",
        "scope": list(SCOPE_FILES),
        "pin_policy": "MINIMAL_SCOPE_REPLACEMENT_Q3B",
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": True,
        "non_mass_defaults_changed": False,
        "official_tag_or_release_created": False,
        "release_posture": "HOLD",
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "epoch_v2_artifacts_modified": False,
        "mol_r1_closed_by_epoch_v3": False,
        "coverage_closed_by_epoch_v3": False,
        "gates": gates_compact,
        "_internal_epoch_v3_delta_entries": g2.get("epoch_v3_delta_entries", []),
    }


EPOCH_V3_SOURCE_BASELINE_CONTRACTS_RS = r'''//! Epoch v3 active source-identity and `src/lib.rs` AST symbol-export guard
//! (owner decision `OD-REL-EPOCH-V3-20261207`, promotion opening
//! `OD-EPOCH-V3-MASS-DEFAULT-OPEN-20261209`, minimal pin replacement `Q3(b)`).
//!
//! Works directly from the filesystem relative to `CARGO_MANIFEST_DIR` (zero
//! `git` subprocess calls), so verification succeeds identically inside
//! git-less restored source archives. Preserves legacy Epoch v1 `g3`/`h2`
//! test files, snapshots, and all Epoch v2 artifacts completely untouched.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

const BASELINE_REL: &str = "research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json";
const OWNER_DECISION_REL: &str = "research/epoch_v3_mass_fast_20261209/OWNER_DECISION_G_E3_1.json";
const LIB_MANIFEST_REL: &str = "research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json";
const LIB_RS_REL: &str = "crates/rodas5p-integrators/src/lib.rs";
const RESEARCH_GATES_CFG: &str = "#[cfg(feature = \"research-gates\")]";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct AstItem {
    item_kind: String,
    canonical_path: String,
    visibility: String,
    cfg_predicate: Option<String>,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for b in digest {
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn strip_comments(source: &str) -> Result<String, String> {
    let chars: Vec<char> = source.chars().collect();
    let n = chars.len();
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < n {
        let ch = chars[i];
        if ch == '"' {
            out.push(ch);
            i += 1;
            while i < n {
                let c = chars[i];
                out.push(c);
                i += 1;
                if c == '\\' && i < n {
                    out.push(chars[i]);
                    i += 1;
                } else if c == '"' {
                    break;
                }
            }
            continue;
        }
        if ch == '/' && i + 1 < n && chars[i + 1] == '/' {
            i += 2;
            while i < n && chars[i] != '\n' {
                i += 1;
            }
            if i < n && chars[i] == '\n' {
                out.push('\n');
                i += 1;
            }
            continue;
        }
        if ch == '/' && i + 1 < n && chars[i + 1] == '*' {
            let mut depth = 1usize;
            i += 2;
            while i < n && depth > 0 {
                if chars[i] == '/' && i + 1 < n && chars[i + 1] == '*' {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && i + 1 < n && chars[i + 1] == '/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if depth != 0 {
                return Err("unterminated block comment".to_string());
            }
            out.push(' ');
            continue;
        }
        out.push(ch);
        i += 1;
    }
    Ok(out)
}

fn read_balanced(
    chars: &[char],
    start: usize,
    open_ch: char,
    close_ch: char,
) -> Result<(String, usize), String> {
    let n = chars.len();
    if start >= n || chars[start] != open_ch {
        return Err(format!("expected '{open_ch}' at offset {start}"));
    }
    let mut depth = 1usize;
    let mut i = start + 1;
    while i < n && depth > 0 {
        let c = chars[i];
        if c == '"' {
            i += 1;
            while i < n {
                if chars[i] == '\\' && i + 1 < n {
                    i += 2;
                } else if chars[i] == '"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        if c == open_ch {
            depth += 1;
        } else if c == close_ch {
            depth -= 1;
            if depth == 0 {
                let inner: String = chars[(start + 1)..i].iter().collect();
                return Ok((inner, i + 1));
            }
        }
        i += 1;
    }
    Err(format!("unbalanced '{open_ch}...{close_ch}' at {start}"))
}

fn normalize_meta_tokens(expr: &str) -> String {
    let chars: Vec<char> = expr.chars().collect();
    let n = chars.len();
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '"' {
            let mut j = i + 1;
            while j < n {
                if chars[j] == '\\' && j + 1 < n {
                    j += 2;
                } else if chars[j] == '"' {
                    j += 1;
                    break;
                } else {
                    j += 1;
                }
            }
            tokens.push(chars[i..j].iter().collect());
            i = j;
            continue;
        }
        if c.is_alphanumeric() || c == '_' {
            let mut j = i + 1;
            while j < n && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            tokens.push(chars[i..j].iter().collect());
            i = j;
            continue;
        }
        if c == ':' && i + 1 < n && chars[i + 1] == ':' {
            tokens.push("::".to_string());
            i += 2;
            continue;
        }
        tokens.push(c.to_string());
        i += 1;
    }

    let mut out = String::new();
    for (idx, tok) in tokens.iter().enumerate() {
        match tok.as_str() {
            "=" => out.push_str(" = "),
            "," => out.push_str(", "),
            "(" | ")" | "::" => out.push_str(tok),
            _ => {
                if idx > 0 && !matches!(tokens[idx - 1].as_str(), "(" | "," | "=" | "::") {
                    out.push(' ');
                }
                out.push_str(tok);
            }
        }
    }
    out
}

fn normalize_cfg_attribute(attr_inner: &str) -> Result<Option<String>, String> {
    let trimmed = attr_inner.trim();
    let Some(after_cfg) = trimmed.strip_prefix("cfg") else {
        return Ok(None);
    };
    let rest = after_cfg.trim_start();
    if !rest.starts_with('(') {
        return Ok(None);
    }
    let rest_chars: Vec<char> = rest.chars().collect();
    let (inner, end_idx) = read_balanced(&rest_chars, 0, '(', ')')?;
    let trailing: String = rest_chars[end_idx..].iter().collect();
    if !trailing.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(format!("#[cfg({})]", normalize_meta_tokens(&inner))))
}

fn tokenize_statement(stmt: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = stmt.chars().collect();
    let n = chars.len();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == ':' && i + 1 < n && chars[i + 1] == ':' {
            tokens.push("::".to_string());
            i += 2;
            continue;
        }
        if matches!(c, '{' | '}' | '(' | ')' | ',' | '*') {
            tokens.push(c.to_string());
            i += 1;
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut j = i + 1;
            while j < n && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            tokens.push(chars[i..j].iter().collect());
            i = j;
            continue;
        }
        return Err(format!("unexpected character '{c}' in statement: {stmt}"));
    }
    Ok(tokens)
}

fn expand_use_tree(
    tokens: &[String],
    mut pos: usize,
    prefix: &[String],
) -> Result<(Vec<String>, usize), String> {
    let n = tokens.len();
    let mut segments = prefix.to_vec();
    if pos < n && tokens[pos] == "::" {
        pos += 1;
    }
    while pos < n {
        let tok = tokens[pos].as_str();
        if tok == "{" {
            pos += 1;
            let mut results = Vec::new();
            while pos < n && tokens[pos] != "}" {
                let (sub, next_pos) = expand_use_tree(tokens, pos, &segments)?;
                results.extend(sub);
                pos = next_pos;
                if pos < n && tokens[pos] == "," {
                    pos += 1;
                } else if pos < n && tokens[pos] == "}" {
                    break;
                } else {
                    return Err(format!("expected ',' or '}}' in use tree at pos {pos}"));
                }
            }
            if pos >= n || tokens[pos] != "}" {
                return Err("unterminated '{' in use tree".to_string());
            }
            return Ok((results, pos + 1));
        }
        if tok == "*" {
            let path = if segments.is_empty() {
                "*".to_string()
            } else {
                format!("{}::*", segments.join("::"))
            };
            return Ok((vec![path], pos + 1));
        }
        let first_ch = tok.chars().next().unwrap_or('\0');
        if !(first_ch.is_alphabetic() || first_ch == '_') {
            return Err(format!("expected identifier in use tree, got '{tok}'"));
        }
        if tok == "self" && !segments.is_empty() {
            pos += 1;
        } else {
            segments.push(tok.to_string());
            pos += 1;
        }
        if pos < n && tokens[pos] == "::" {
            pos += 1;
            continue;
        }
        if pos < n && tokens[pos] == "as" {
            pos += 1;
            if pos >= n {
                return Err("expected alias after 'as'".to_string());
            }
            let alias = &tokens[pos];
            pos += 1;
            return Ok((vec![format!("{} as {alias}", segments.join("::"))], pos));
        }
        return Ok((vec![segments.join("::")], pos));
    }
    Err("unexpected end of use tree".to_string())
}

fn parse_statement(stmt: &str, cfg_predicate: Option<String>) -> Result<Vec<AstItem>, String> {
    let tokens = tokenize_statement(stmt)?;
    if tokens.is_empty() {
        return Err("empty top-level statement".to_string());
    }
    let mut pos = 0usize;
    let visibility = if tokens[pos] == "pub" {
        pos += 1;
        if pos < tokens.len() && tokens[pos] == "(" {
            let mut depth = 1usize;
            let mut inner = Vec::new();
            pos += 1;
            while pos < tokens.len() && depth > 0 {
                if tokens[pos] == "(" {
                    depth += 1;
                } else if tokens[pos] == ")" {
                    depth -= 1;
                    if depth == 0 {
                        pos += 1;
                        break;
                    }
                }
                inner.push(tokens[pos].as_str());
                pos += 1;
            }
            format!("pub({})", inner.join(" "))
        } else {
            "pub".to_string()
        }
    } else {
        "private".to_string()
    };

    if pos >= tokens.len() {
        return Err(format!("incomplete item after visibility: {stmt}"));
    }
    let kw = tokens[pos].as_str();
    pos += 1;

    match kw {
        "mod" => {
            if pos != tokens.len() - 1 {
                return Err(format!("unexpected tokens in mod declaration: {stmt}"));
            }
            Ok(vec![AstItem {
                item_kind: "mod".to_string(),
                canonical_path: tokens[pos].clone(),
                visibility,
                cfg_predicate,
            }])
        }
        "use" => {
            let (paths, next_pos) = expand_use_tree(&tokens, pos, &[])?;
            if next_pos != tokens.len() {
                return Err(format!("trailing tokens in use statement: {stmt}"));
            }
            let item_kind = if visibility == "pub" {
                "pub_use"
            } else {
                "use"
            };
            Ok(paths
                .into_iter()
                .map(|canonical_path| AstItem {
                    item_kind: item_kind.to_string(),
                    canonical_path,
                    visibility: visibility.clone(),
                    cfg_predicate: cfg_predicate.clone(),
                })
                .collect())
        }
        _ => Err(format!("unsupported top-level keyword '{kw}': {stmt}")),
    }
}

fn parse_lib_rs_items(source: &str) -> Result<Vec<AstItem>, String> {
    let clean = strip_comments(source)?;
    let chars: Vec<char> = clean.chars().collect();
    let n = chars.len();
    let mut items = Vec::new();
    let mut pending_cfgs: Vec<String> = Vec::new();
    let mut i = 0usize;

    while i < n {
        while i < n && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        if chars[i] == '#' {
            let mut j = i + 1;
            while j < n && chars[j].is_whitespace() {
                j += 1;
            }
            if j < n && chars[j] == '!' {
                if !pending_cfgs.is_empty() {
                    return Err("inner attribute after outer #[cfg]".to_string());
                }
                j += 1;
                while j < n && chars[j].is_whitespace() {
                    j += 1;
                }
                let (_, next_i) = read_balanced(&chars, j, '[', ']')?;
                i = next_i;
                continue;
            }
            let (attr_inner, next_i) = read_balanced(&chars, j, '[', ']')?;
            if let Some(cfg) = normalize_cfg_attribute(&attr_inner)? {
                pending_cfgs.push(cfg);
            }
            i = next_i;
            continue;
        }

        let stmt_start = i;
        let mut brace_depth = 0usize;
        let mut paren_depth = 0usize;
        let mut bracket_depth = 0usize;
        let mut found_semi = false;
        while i < n {
            let c = chars[i];
            if c == '"' {
                i += 1;
                while i < n {
                    if chars[i] == '\\' && i + 1 < n {
                        i += 2;
                    } else if chars[i] == '"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            match c {
                '{' => brace_depth += 1,
                '}' => {
                    brace_depth = brace_depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("unmatched '}}' at {i}"))?;
                }
                '(' => paren_depth += 1,
                ')' => {
                    paren_depth = paren_depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("unmatched ')' at {i}"))?;
                }
                '[' => bracket_depth += 1,
                ']' => {
                    bracket_depth = bracket_depth
                        .checked_sub(1)
                        .ok_or_else(|| format!("unmatched ']' at {i}"))?;
                }
                ';' if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                    let stmt: String = chars[stmt_start..i].iter().collect();
                    i += 1;
                    found_semi = true;
                    let cfg_predicate = match pending_cfgs.len() {
                        0 => None,
                        1 => Some(pending_cfgs[0].clone()),
                        _ => {
                            let uniq: BTreeSet<String> = pending_cfgs.iter().cloned().collect();
                            Some(uniq.into_iter().collect::<Vec<_>>().join(" && "))
                        }
                    };
                    pending_cfgs.clear();
                    items.extend(parse_statement(&stmt, cfg_predicate)?);
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        if !found_semi {
            return Err("unterminated top-level statement in lib.rs".to_string());
        }
    }

    if !pending_cfgs.is_empty() {
        return Err("dangling outer #[cfg] attribute at EOF".to_string());
    }

    items.sort();
    Ok(items)
}

fn canonical_items_sha256(items: &[AstItem]) -> String {
    let mut buf = String::new();
    for it in items {
        let cfg = it.cfg_predicate.as_deref().unwrap_or("NONE");
        let _ = writeln!(
            &mut buf,
            "{}|{}|{}|{cfg}",
            it.item_kind, it.visibility, it.canonical_path
        );
    }
    sha256_hex(buf.as_bytes())
}

fn load_expected_ast_items(manifest: &Value) -> Vec<AstItem> {
    let raw_items = manifest["items"]
        .as_array()
        .expect("manifest items must be a JSON array");
    let mut out: Vec<AstItem> = raw_items
        .iter()
        .map(|entry| AstItem {
            item_kind: entry["item_kind"]
                .as_str()
                .expect("item_kind str")
                .to_string(),
            canonical_path: entry["canonical_path"]
                .as_str()
                .expect("canonical_path str")
                .to_string(),
            visibility: entry["visibility"]
                .as_str()
                .expect("visibility str")
                .to_string(),
            cfg_predicate: entry["cfg_predicate"].as_str().map(ToString::to_string),
        })
        .collect();
    out.sort();
    out
}

#[test]
fn epoch_v3_baseline_files_and_legacy_g3_h2_pins_match_filesystem() {
    let root = workspace_root();
    let baseline_bytes = std::fs::read(root.join(BASELINE_REL))
        .unwrap_or_else(|e| panic!("failed to read {BASELINE_REL}: {e}"));
    let baseline: Value =
        serde_json::from_slice(&baseline_bytes).expect("valid SELECTED_EPOCH_V3_BASELINE.json");

    assert_eq!(
        baseline["schema"].as_str(),
        Some("vigilode.source-baseline.epoch-v3.v1")
    );
    assert_eq!(
        baseline["owner_decision_id"].as_str(),
        Some("OD-REL-EPOCH-V3-20261207")
    );
    assert_eq!(
        baseline["pin_policy"].as_str(),
        Some("MINIMAL_SCOPE_REPLACEMENT_Q3B")
    );
    assert_eq!(
        baseline["legacy_v1_status"].as_str(),
        Some("HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206")
    );
    assert_eq!(
        baseline["legacy_v2_status"].as_str(),
        Some("HISTORICAL_EPOCH_V2_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V3_20261207")
    );
    assert_eq!(baseline["vr2a_no_repin_preserved"].as_bool(), Some(true));
    assert_eq!(baseline["legacy_g3_h2_modified"].as_bool(), Some(false));
    assert_eq!(
        baseline["epoch_v2_artifacts_modified"].as_bool(),
        Some(false)
    );
    assert_eq!(
        baseline["semantic_equivalence_claimed"].as_bool(),
        Some(false)
    );
    assert_eq!(
        baseline["cost_memory_api_equivalence_claimed"].as_bool(),
        Some(false)
    );
    assert_eq!(baseline["mol_r1_closed_by_epoch_v3"].as_bool(), Some(false));
    assert_eq!(
        baseline["coverage_closed_by_epoch_v3"].as_bool(),
        Some(false)
    );
    assert_eq!(baseline["original_G0_achieved"].as_bool(), Some(false));
    assert_eq!(baseline["g0_requalified"].as_bool(), Some(false));
    assert_eq!(baseline["production_default_changed"].as_bool(), Some(true));
    assert_eq!(baseline["non_mass_defaults_changed"].as_bool(), Some(false));
    assert_eq!(
        baseline["official_tag_or_release_created"].as_bool(),
        Some(false)
    );
    assert_eq!(baseline["release_posture"].as_str(), Some("HOLD"));

    // Verify owner decision file is present and explicitly acknowledged.
    let od_bytes = std::fs::read(root.join(OWNER_DECISION_REL))
        .unwrap_or_else(|e| panic!("failed to read {OWNER_DECISION_REL}: {e}"));
    let od: Value = serde_json::from_slice(&od_bytes).expect("valid OWNER_DECISION_G_E3_1.json");
    assert_eq!(
        od["owner_decision_id"].as_str(),
        Some("OD-REL-EPOCH-V3-20261207")
    );
    let acks = od["acknowledged_non_equivalences"]
        .as_array()
        .expect("acknowledged_non_equivalences array");
    assert_eq!(acks.len(), 1);
    assert_eq!(
        acks[0]["path"].as_str(),
        Some("crates/vigilode/src/solve.rs")
    );
    assert_eq!(acks[0]["acknowledged"].as_bool(), Some(true));
    assert!(
        acks[0]["owner_acknowledgement_verbatim"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
    );

    // 1. Verify all 16 Epoch v1 lineage files directly from filesystem.
    let lineage = baseline["epoch_v1_lineage_files"]
        .as_array()
        .expect("epoch_v1_lineage_files array");
    assert_eq!(lineage.len(), 16, "expected 16 Epoch v1 lineage files");
    for entry in lineage {
        let rel = entry["path"].as_str().expect("lineage path");
        let exp_sha = entry["sha256"].as_str().expect("lineage sha256");
        let exp_bytes = entry["bytes"].as_u64().expect("lineage bytes") as usize;
        let data = std::fs::read(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read lineage file {rel}: {e}"));
        assert_eq!(data.len(), exp_bytes, "byte length mismatch on {rel}");
        assert_eq!(sha256_hex(&data), exp_sha, "SHA-256 mismatch on {rel}");
    }

    // 2. Verify all 104 crates delta files (103 unchanged from Epoch v2 + crates/vigilode/src/solve.rs replaced).
    let delta = baseline["crates_delta_since_472004029"]
        .as_array()
        .expect("crates_delta_since_472004029 array");
    assert_eq!(
        delta.len(),
        104,
        "expected 104 minimal-replacement Epoch v3 delta files"
    );
    let mut replaced_count = 0usize;
    for entry in delta {
        let rel = entry["path"].as_str().expect("delta path");
        let deleted = entry["deleted"].as_bool().unwrap_or(false);
        if entry["replaced_in_epoch_v3"].as_bool().unwrap_or(false) {
            assert_eq!(rel, "crates/vigilode/src/solve.rs");
            replaced_count += 1;
        }
        let full = root.join(rel);
        if deleted {
            assert!(
                !full.exists(),
                "deleted crates file unexpectedly exists: {rel}"
            );
            continue;
        }
        let exp_sha = entry["sha256"].as_str().expect("delta sha256");
        let exp_bytes = entry["bytes"].as_u64().expect("delta bytes") as usize;
        let data = std::fs::read(&full)
            .unwrap_or_else(|e| panic!("failed to read crates delta file {rel}: {e}"));
        assert_eq!(data.len(), exp_bytes, "byte length mismatch on {rel}");
        assert_eq!(sha256_hex(&data), exp_sha, "SHA-256 mismatch on {rel}");
    }
    assert_eq!(
        replaced_count, 1,
        "exactly one scope entry replaced in Epoch v3"
    );

    // 3. Verify legacy g3/h2 original test files remain byte-identical to Epoch v1 and snapshots.
    let legacy_tests = baseline["legacy_original_tests"]
        .as_object()
        .expect("legacy_original_tests object");
    assert_eq!(legacy_tests.len(), 2);
    for (rel, spec) in legacy_tests {
        let exp_sha = spec["epoch_v1_sha256"].as_str().expect("epoch_v1_sha256");
        let exp_bytes = spec["epoch_v1_bytes"].as_u64().expect("epoch_v1_bytes") as usize;
        let snap_rel = spec["snapshot"].as_str().expect("snapshot path");

        let live = std::fs::read(root.join(rel))
            .unwrap_or_else(|e| panic!("failed to read legacy test {rel}: {e}"));
        let snap = std::fs::read(root.join(snap_rel))
            .unwrap_or_else(|e| panic!("failed to read snapshot {snap_rel}: {e}"));
        assert_eq!(live.len(), exp_bytes, "legacy test length changed: {rel}");
        assert_eq!(sha256_hex(&live), exp_sha, "legacy test mutated: {rel}");
        assert_eq!(
            live, snap,
            "legacy test differs from preserved snapshot: {rel}"
        );
    }
}

#[test]
fn epoch_v3_lib_rs_ast_symbol_export_manifest_remains_identical_to_epoch_v2() {
    let root = workspace_root();
    let manifest_bytes = std::fs::read(root.join(LIB_MANIFEST_REL))
        .unwrap_or_else(|e| panic!("failed to read {LIB_MANIFEST_REL}: {e}"));
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).expect("valid LIB_RS_SYMBOL_EXPORT_MANIFEST.json");
    assert_eq!(
        manifest["schema"].as_str(),
        Some("vigilode.lib-rs-symbol-export-manifest.v1")
    );

    let lib_bytes = std::fs::read(root.join(LIB_RS_REL))
        .unwrap_or_else(|e| panic!("failed to read {LIB_RS_REL}: {e}"));
    assert_eq!(
        lib_bytes.len(),
        manifest["bytes"].as_u64().expect("bytes") as usize
    );
    assert_eq!(
        sha256_hex(&lib_bytes),
        manifest["raw_sha256"].as_str().expect("raw_sha256")
    );

    let lib_source = std::str::from_utf8(&lib_bytes).expect("lib.rs UTF-8");
    let actual_items = parse_lib_rs_items(lib_source).expect("parse src/lib.rs");
    let expected_items = load_expected_ast_items(&manifest);
    assert_eq!(
        actual_items, expected_items,
        "parsed src/lib.rs AST items differ from LIB_RS_SYMBOL_EXPORT_MANIFEST.json"
    );
    assert_eq!(
        canonical_items_sha256(&actual_items),
        manifest["canonical_items_sha256"]
            .as_str()
            .expect("canonical_items_sha256")
    );

    let total_mods = actual_items
        .iter()
        .filter(|it| it.item_kind == "mod")
        .count();
    let pub_mods = actual_items
        .iter()
        .filter(|it| it.item_kind == "mod" && it.visibility == "pub")
        .count();
    let private_mods = actual_items
        .iter()
        .filter(|it| it.item_kind == "mod" && it.visibility == "private")
        .count();
    let total_pub_uses = actual_items
        .iter()
        .filter(|it| it.item_kind == "pub_use")
        .count();
    let rg_mods = actual_items
        .iter()
        .filter(|it| {
            it.item_kind == "mod" && it.cfg_predicate.as_deref() == Some(RESEARCH_GATES_CFG)
        })
        .count();
    let rg_pub_uses = actual_items
        .iter()
        .filter(|it| {
            it.item_kind == "pub_use" && it.cfg_predicate.as_deref() == Some(RESEARCH_GATES_CFG)
        })
        .count();

    assert_eq!(total_mods, 135);
    assert_eq!(pub_mods, 64);
    assert_eq!(private_mods, 71);
    assert_eq!(total_pub_uses, 1065);
    assert_eq!(rg_mods, 20);
    assert_eq!(rg_pub_uses, 187);
}
'''


def materialize_cutover(repo: Path, commit1_ref: str, gate_dir: Path) -> int:
    commit1_sha, commit1_tree = resolve_commit(repo, commit1_ref)
    head_sha = git_text(repo, "rev-parse", "HEAD").strip()
    if head_sha != commit1_sha:
        print(
            f"ERROR: --materialize-cutover requires HEAD == commit1 (HEAD={head_sha}, commit1={commit1_sha})",
            file=sys.stderr,
        )
        return 1

    porcelain = git_text(repo, "status", "--porcelain").strip()
    if porcelain:
        print(
            f"ERROR: --materialize-cutover requires a clean worktree; dirty status:\n{porcelain}",
            file=sys.stderr,
        )
        return 1

    summary_full = run_precutover_verification(repo, commit1_sha, gate_dir)
    delta_entries = summary_full.pop("_internal_epoch_v3_delta_entries")
    if summary_full["overall_status"] != "PASS":
        print(
            f"ERROR: --materialize-cutover REFUSED because G-E3-1..6 failed on {commit1_sha}:",
            file=sys.stderr,
        )
        print(json.dumps(summary_full, indent=2), file=sys.stderr)
        return 1

    od = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
    v2 = json.loads(git_text(repo, "show", f"{commit1_sha}:{EPOCH_V2_BASELINE_REL}"))

    # 1. Write G_E3_PRECUTOVER_SUMMARY.json bound to exact Commit 1
    summary_path = repo / CUTOVER_SUMMARY_REL
    summary_path.write_text(json.dumps(summary_full, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    # 2. Write SELECTED_EPOCH_V3_BASELINE.json (minimal pin replacement Q3(b))
    selected_v3 = {
        "schema": "vigilode.source-baseline.epoch-v3.v1",
        "owner_decision_id": OWNER_DECISION_ID,
        "promotion_opening_decision_id": PROMOTION_OPENING_ID,
        "owner_decision_ref": OWNER_DECISION_REL,
        "precutover_summary_ref": CUTOVER_SUMMARY_REL,
        "epoch_id": "epoch-v3",
        "pin_policy": "MINIMAL_SCOPE_REPLACEMENT_Q3B",
        "scope": list(SCOPE_FILES),
        "supersedes_epoch": f"epoch-v2@{EPOCH_V2_BASELINE_COMMIT}",
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "selected_code_baseline_commit": commit1_sha,
        "selected_code_baseline_tree": commit1_tree,
        "epoch_v2_baseline_commit": EPOCH_V2_BASELINE_COMMIT,
        "full_gate_reference_commit": FULL_GATE_COMMIT,
        "legacy_v1_last_sentinel_commit": LEGACY_V1_COMMIT,
        "legacy_v1_status": LEGACY_V1_STATUS_POST_CUTOVER,
        "legacy_v2_status": LEGACY_V2_STATUS_POST_CUTOVER,
        "lib_rs_unchanged_from_epoch_v2": True,
        "lib_rs_symbol_export_manifest_ref": EPOCH_V2_LIB_MANIFEST_REL,
        "lib_rs_raw_sha256": summary_full["gates"]["G-E3-4"]["live_lib_rs_raw_sha256"],
        "lib_rs_canonical_items_sha256": summary_full["gates"]["G-E3-4"]["live_lib_rs_canonical_items_sha256"],
        "lib_rs_summary": summary_full["gates"]["G-E3-4"]["live_lib_rs_summary"],
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "epoch_v2_artifacts_modified": False,
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "mol_r1_closed_by_epoch_v3": False,
        "coverage_closed_by_epoch_v3": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": True,
        "non_mass_defaults_changed": False,
        "official_tag_or_release_created": False,
        "release_posture": "HOLD",
        "precutover_gates_passed": {
            gid: summary_full["gates"][gid]["status"]
            for gid in ("G-E3-1", "G-E3-2", "G-E3-3", "G-E3-4", "G-E3-5", "G-E3-6")
        },
        "acknowledged_non_equivalences": od["acknowledged_non_equivalences"],
        "legacy_original_tests": LEGACY_G3_H2_PINS,
        "epoch_v1_lineage_files": v2["epoch_v1_lineage_files"],
        "crates_delta_since_472004029_count": len(delta_entries),
        "crates_delta_since_472004029": delta_entries,
    }
    baseline_path = repo / CUTOVER_BASELINE_REL
    baseline_path.write_text(json.dumps(selected_v3, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")

    # 3. Write crates/rodas5p-integrators/tests/epoch_v3_source_baseline_contracts.rs
    test_path = repo / CUTOVER_TEST_REL
    test_path.write_text(EPOCH_V3_SOURCE_BASELINE_CONTRACTS_RS, encoding="utf-8")

    result = {
        "action": "materialize_cutover",
        "status": "MATERIALIZED_READY_FOR_COMMIT_2",
        "owner_decision_id": OWNER_DECISION_ID,
        "selected_code_baseline_commit": commit1_sha,
        "selected_code_baseline_tree": commit1_tree,
        "materialized_files": [
            {
                "path": CUTOVER_SUMMARY_REL,
                "sha256": sha256_bytes(summary_path.read_bytes()),
                "bytes": summary_path.stat().st_size,
            },
            {
                "path": CUTOVER_BASELINE_REL,
                "sha256": sha256_bytes(baseline_path.read_bytes()),
                "bytes": baseline_path.stat().st_size,
            },
            {
                "path": CUTOVER_TEST_REL,
                "sha256": sha256_bytes(test_path.read_bytes()),
                "bytes": test_path.stat().st_size,
            },
        ],
    }
    print(json.dumps(result, indent=2))
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument("--verify-precutover", action="store_true")
    mode.add_argument("--materialize-cutover", action="store_true")
    ap.add_argument("--repo", type=Path, required=True)
    ap.add_argument("--commit1", required=True)
    ap.add_argument("--gate-dir", type=Path, required=True)
    ap.add_argument("--output", type=Path)
    args = ap.parse_args(argv)

    repo = args.repo.resolve()
    gate_dir = args.gate_dir.resolve()

    if args.verify_precutover:
        summary = run_precutover_verification(repo, args.commit1, gate_dir)
        summary.pop("_internal_epoch_v3_delta_entries", None)
        text = json.dumps(summary, indent=2, ensure_ascii=False) + "\n"
        if args.output is not None:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(text, encoding="utf-8")
        print(text, end="")
        return 0 if summary["overall_status"] == "PASS" else 1

    return materialize_cutover(repo, args.commit1, gate_dir)


if __name__ == "__main__":
    sys.exit(main())
