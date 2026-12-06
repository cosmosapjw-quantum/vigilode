#!/usr/bin/env python3
"""Dual-Epoch v2 pre-cutover gate verifier and two-commit cutover materializer.

Enforces strict two-commit separation for owner decision OD-REL-EPOCH-V2-20261206:
  1. --verify-precutover: checks G-E2-1..G-E2-5 fail-closed on Commit 1
     (CODE_AND_GATES_BASELINE_COMMIT) and writes G_E2_PRECUTOVER_SUMMARY.json.
  2. --materialize-cutover: refuses unless --verify-precutover passes live on
     exact clean HEAD == Commit 1, then materializes Commit 2 cutover artifacts:
       - research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json
       - research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json
       - crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs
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

OWNER_DECISION_ID = "OD-REL-EPOCH-V2-20261206"
LEGACY_V1_COMMIT = "9daf78fdb5e76db0b5ecb522c0fef86b3027e01f"
FULL_GATE_COMMIT = "472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a"
LEGACY_V1_STATUS_POST_CUTOVER = (
    "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206"
)

OWNER_DECISION_REL = (
    "research/vigilode_release/20261206_owner_decisions/source_pins/"
    "OWNER_DECISION_G_E2_1.json"
)
SELECTED_V1_BASELINE_REL = (
    "research/vigilode_release/20261206_frg/source_pins/SELECTED_SOURCE_BASELINE.json"
)
EPOCH_MIGRATION_SPEC_REL = (
    "research/vigilode_release/20261206_blockers/source_pins/EPOCH_MIGRATION_SPEC.json"
)
LIB_RS_REL = "crates/rodas5p-integrators/src/lib.rs"

CUTOVER_LIB_MANIFEST_REL = (
    "research/vigilode_release/20261206_owner_decisions/source_pins/"
    "LIB_RS_SYMBOL_EXPORT_MANIFEST.json"
)
CUTOVER_BASELINE_REL = (
    "research/vigilode_release/20261206_owner_decisions/source_pins/"
    "SELECTED_EPOCH_V2_BASELINE.json"
)
CUTOVER_TEST_REL = (
    "crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs"
)
CUTOVER_ONLY_FILES = (
    CUTOVER_LIB_MANIFEST_REL,
    CUTOVER_BASELINE_REL,
    CUTOVER_TEST_REL,
)

REQUIRED_6_CHANGED_FILES = (
    "crates/rodas5p-integrators/src/sequential.rs",
    "crates/rodas5p-integrators/src/problem.rs",
    "crates/rodas5p-integrators/src/integrate.rs",
    "crates/rodas5p-core/src/norms.rs",
    "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs",
    "crates/rodas5p-integrators/src/lib.rs",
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
REQUIRED_G_E2_3_BINARIES: tuple[tuple[str, str, int, str], ...] = (
    ("rodas5p-core", "core_contracts", 0, "crates/rodas5p-core/tests/core_contracts.rs"),
    (
        "rodas5p-core",
        "allocation_contracts",
        0,
        "crates/rodas5p-core/tests/allocation_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "frg_attempt_contract",
        0,
        "crates/rodas5p-integrators/tests/frg_attempt_contract.rs",
    ),
    (
        "rodas5p-integrators",
        "sp01_dupfix_adoption",
        1,
        "crates/rodas5p-integrators/tests/sp01_dupfix_adoption.rs",
    ),
    (
        "rodas5p-integrators",
        "sequential_estimate_failure_contracts",
        0,
        "crates/rodas5p-integrators/tests/sequential_estimate_failure_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "inner_forcing_resolution_contracts",
        0,
        "crates/rodas5p-integrators/tests/inner_forcing_resolution_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "rnext07_model_epoch",
        0,
        "crates/rodas5p-integrators/tests/rnext07_model_epoch.rs",
    ),
    (
        "rodas5p-integrators",
        "generic_problem_contracts",
        0,
        "crates/rodas5p-integrators/tests/generic_problem_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "frg_guard_contract",
        0,
        "crates/rodas5p-integrators/tests/frg_guard_contract.rs",
    ),
    (
        "rodas5p-integrators",
        "a1_homotopy_counter_reconciliation",
        0,
        "crates/rodas5p-integrators/tests/a1_homotopy_counter_reconciliation.rs",
    ),
    (
        "rodas5p-integrators",
        "adaptive_rodas_contracts",
        0,
        "crates/rodas5p-integrators/tests/adaptive_rodas_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "clipped_controller_contracts",
        0,
        "crates/rodas5p-integrators/tests/clipped_controller_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "r2_workspace_contracts",
        0,
        "crates/rodas5p-integrators/tests/r2_workspace_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "mf_adaptive_shipped_bits",
        0,
        "crates/rodas5p-integrators/tests/mf_adaptive_shipped_bits.rs",
    ),
    (
        "rodas5p-integrators",
        "mf_adaptive_contracts",
        0,
        "crates/rodas5p-integrators/tests/mf_adaptive_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "current_w_projection_contracts",
        0,
        "crates/rodas5p-integrators/tests/current_w_projection_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "current_w_v2_contracts",
        0,
        "crates/rodas5p-integrators/tests/current_w_v2_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "uc_mf_preconditioner_slot_contracts",
        0,
        "crates/rodas5p-integrators/tests/uc_mf_preconditioner_slot_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "g1_physical_krylov_contracts",
        0,
        "crates/rodas5p-integrators/tests/g1_physical_krylov_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "s04_defect_contracts",
        0,
        "crates/rodas5p-integrators/tests/s04_defect_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "g3_consumer_and_fastlane_contracts",
        0,
        "crates/rodas5p-integrators/tests/g3_consumer_and_fastlane_contracts.rs",
    ),
    (
        "rodas5p-integrators",
        "epoch_v2_constructor_delta_contracts",
        0,
        "crates/rodas5p-integrators/tests/epoch_v2_constructor_delta_contracts.rs",
    ),
)

REQUIRED_G_E2_4_BUILDS: tuple[dict[str, Any], ...] = (
    {
        "id": "rodas5p_integrators_no_default_features",
        "crate": "rodas5p-integrators",
        "kind": "no_default_features",
    },
    {
        "id": "rodas5p_integrators_research_gates",
        "crate": "rodas5p-integrators",
        "kind": "single_feature",
        "feature": "research-gates",
    },
    {
        "id": "rodas5p_integrators_retro_dictionary",
        "crate": "rodas5p-integrators",
        "kind": "single_feature",
        "feature": "retro-dictionary",
    },
    {
        "id": "rodas5p_integrators_polynomial_events",
        "crate": "rodas5p-integrators",
        "kind": "single_feature",
        "feature": "polynomial-events",
    },
    {
        "id": "rodas5p_integrators_all_features",
        "crate": "rodas5p-integrators",
        "kind": "all_features",
    },
    {
        "id": "vigilode_all_targets",
        "crate": "vigilode",
        "kind": "all_targets",
    },
)

EXPECTED_LIB_RS_COUNTS = {
    "total_mods": 135,
    "pub_mods": 64,
    "private_mods": 71,
    "total_pub_uses": 1065,
    "research_gates_mods": 20,
    "research_gates_pub_uses": 187,
}

TEST_RESULT_RE = re.compile(
    r"test result:\s+(ok|FAILED)\.\s+(\d+)\s+passed;\s+(\d+)\s+failed;\s+"
    r"(\d+)\s+ignored;\s+(\d+)\s+measured;\s+(\d+)\s+filtered out"
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_ast_module() -> Any:
    mod_path = Path(__file__).resolve().parent / "extract_lib_rs_ast_manifest.py"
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


def _resolve_log_text(
    receipt: dict[str, Any],
    inline_key: str,
    path_key: str,
    sha_key: str,
    receipt_file: Path,
    gate_dir: Path,
    repo: Path,
) -> tuple[str | None, str | None]:
    """Return `(text, error_reason)` for stdout/stderr of a command receipt."""
    if isinstance(receipt.get(inline_key), str):
        text = receipt[inline_key]
        expected_sha = receipt.get(sha_key)
        if isinstance(expected_sha, str) and sha256_bytes(text.encode("utf-8")) != expected_sha:
            return None, f"{inline_key} SHA-256 mismatch in {receipt_file}"
        return text, None
    raw_path = receipt.get(path_key)
    if not isinstance(raw_path, str) or not raw_path:
        return None, f"missing {inline_key}/{path_key} in {receipt_file}"
    cand = Path(raw_path)
    search_paths = (
        [cand]
        if cand.is_absolute()
        else [receipt_file.parent / cand, gate_dir / cand, repo / cand]
    )
    found: Path | None = None
    for p in search_paths:
        if p.is_file():
            found = p
            break
    if found is None:
        return None, f"{path_key} file not found ({raw_path}) referenced by {receipt_file}"
    raw_bytes = found.read_bytes()
    expected_sha = receipt.get(sha_key)
    if isinstance(expected_sha, str) and sha256_bytes(raw_bytes) != expected_sha:
        return None, f"{path_key} SHA-256 mismatch for {found}"
    return raw_bytes.decode("utf-8", errors="replace"), None


def discover_gate_json_docs(gate_dir: Path) -> list[tuple[Path, Any]]:
    docs: list[tuple[Path, Any]] = []
    if not gate_dir.is_dir():
        return docs
    for path in sorted(gate_dir.rglob("*.json")):
        if path.name == "G_E2_PRECUTOVER_SUMMARY.json":
            continue
        try:
            docs.append((path, json.loads(path.read_text(encoding="utf-8"))))
        except Exception:
            continue
    return docs


def extract_command_receipts(
    docs: list[tuple[Path, Any]],
) -> list[tuple[Path, dict[str, Any]]]:
    receipts: list[tuple[Path, dict[str, Any]]] = []
    for path, doc in docs:
        if isinstance(doc, dict):
            if isinstance(doc.get("argv"), list) and "exit_code" in doc:
                receipts.append((path, doc))
            for key in ("receipts", "commands", "runs"):
                seq = doc.get(key)
                if isinstance(seq, list):
                    for item in seq:
                        if (
                            isinstance(item, dict)
                            and isinstance(item.get("argv"), list)
                            and "exit_code" in item
                        ):
                            receipts.append((path, item))
        elif isinstance(doc, list):
            for item in doc:
                if (
                    isinstance(item, dict)
                    and isinstance(item.get("argv"), list)
                    and "exit_code" in item
                ):
                    receipts.append((path, item))
    return receipts


def _extract_flag_value(argv: list[str], short_flag: str | None, long_flag: str) -> str | None:
    for idx, tok in enumerate(argv):
        if tok == long_flag or (short_flag is not None and tok == short_flag):
            if idx + 1 < len(argv):
                return argv[idx + 1]
        if tok.startswith(long_flag + "="):
            return tok.split("=", 1)[1]
    return None


def _extract_features(argv: list[str]) -> list[str]:
    feats: list[str] = []
    for idx, tok in enumerate(argv):
        if tok in ("--features", "-F") and idx + 1 < len(argv):
            feats.extend(f for f in re.split(r"[,\s]+", argv[idx + 1].strip()) if f)
        elif tok.startswith("--features="):
            val = tok.split("=", 1)[1]
            feats.extend(f for f in re.split(r"[,\s]+", val.strip()) if f)
    return feats


def _receipt_commit_ok(receipt: dict[str, Any], commit1_sha: str) -> tuple[bool, str | None]:
    for key in ("commit", "git_head", "head_commit", "commit_sha"):
        val = receipt.get(key)
        if isinstance(val, str) and val.strip():
            v = val.strip()
            if len(v) == 40 and v != commit1_sha:
                return False, f"receipt {key}={v} != commit1 {commit1_sha}"
            if len(v) < 40 and not commit1_sha.startswith(v):
                return False, f"receipt {key}={v} does not match commit1 {commit1_sha}"
    return True, None


def verify_g_e2_1(repo: Path, commit1_sha: str) -> dict[str, Any]:
    errors: list[str] = []
    od_path = repo / OWNER_DECISION_REL
    if not od_path.is_file():
        return {
            "gate_id": "G-E2-1",
            "status": "FAIL",
            "errors": [f"Missing owner decision file: {OWNER_DECISION_REL}"],
        }
    od = json.loads(od_path.read_text(encoding="utf-8"))

    # Also confirm Commit 1 actually contains OWNER_DECISION_G_E2_1.json with same content.
    if not git_path_exists_in_commit(repo, commit1_sha, OWNER_DECISION_REL):
        errors.append(f"{OWNER_DECISION_REL} is not committed in commit1 {commit1_sha}")
    else:
        od_c1 = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
        if od_c1 != od:
            errors.append(f"{OWNER_DECISION_REL} in worktree differs from commit1 {commit1_sha}")

    required_exact = {
        "owner_decision_id": OWNER_DECISION_ID,
        "selected_option": "DUAL_EPOCH_V2_OPTION_A",
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "g0_requalified": False,
        "production_default_changed": False,
    }
    for k, expected in required_exact.items():
        if od.get(k) != expected:
            errors.append(f"OWNER_DECISION_G_E2_1.{k} = {od.get(k)!r}, expected {expected!r}")

    proto = od.get("two_commit_separation_protocol")
    if not isinstance(proto, dict) or proto.get("mandatory") is not True:
        errors.append("two_commit_separation_protocol.mandatory must be true")

    ack_list = od.get("acknowledged_non_equivalences")
    ack_by_path: dict[str, dict[str, Any]] = {}
    if isinstance(ack_list, list):
        for entry in ack_list:
            if isinstance(entry, dict) and isinstance(entry.get("path"), str):
                ack_by_path[entry["path"]] = entry
    for req_path in REQUIRED_6_CHANGED_FILES:
        entry = ack_by_path.get(req_path)
        if entry is None or entry.get("acknowledged") is not True:
            errors.append(f"Missing acknowledged non-equivalence disclosure for {req_path}")
        elif not entry.get("disclosures"):
            errors.append(f"Empty disclosures list for {req_path}")

    # Enforce strict two-commit separation: cutover artifacts must NOT yet exist in Commit 1!
    premature_cutover = [
        p for p in CUTOVER_ONLY_FILES if git_path_exists_in_commit(repo, commit1_sha, p)
    ]
    if premature_cutover:
        errors.append(
            f"Two-commit separation violated: cutover files already exist in Commit 1: {premature_cutover}"
        )

    return {
        "gate_id": "G-E2-1",
        "status": "PASS" if not errors else "FAIL",
        "owner_decision_id": od.get("owner_decision_id"),
        "selected_option": od.get("selected_option"),
        "acknowledged_files_count": len(
            [p for p in REQUIRED_6_CHANGED_FILES if ack_by_path.get(p, {}).get("acknowledged") is True]
        ),
        "premature_cutover_files_in_commit1": premature_cutover,
        "errors": errors,
    }


def enumerate_crates_delta_since_full_gate(
    repo: Path, commit1_sha: str
) -> list[dict[str, Any]]:
    raw_diff = git_text(
        repo,
        "diff",
        "--name-status",
        "--no-renames",
        f"{FULL_GATE_COMMIT}..{commit1_sha}",
        "--",
        "crates/",
    )
    entries: list[dict[str, Any]] = []
    for line in raw_diff.splitlines():
        line = line.strip()
        if not line:
            continue
        parts = line.split("\t", 1)
        if len(parts) != 2:
            raise ValueError(f"Unexpected git diff --name-status line: {line!r}")
        status, rel_path = parts[0].strip(), parts[1].strip()
        if status == "D":
            entries.append(
                {
                    "path": rel_path,
                    "git_status": status,
                    "deleted": True,
                    "git_blob_sha1": None,
                    "sha256": None,
                    "bytes": 0,
                }
            )
        else:
            blob_sha1 = git_text(repo, "rev-parse", f"{commit1_sha}:{rel_path}").strip()
            blob_data = git_bytes(repo, "show", f"{commit1_sha}:{rel_path}")
            entries.append(
                {
                    "path": rel_path,
                    "git_status": status,
                    "deleted": False,
                    "git_blob_sha1": blob_sha1,
                    "sha256": sha256_bytes(blob_data),
                    "bytes": len(blob_data),
                }
            )
    entries.sort(key=lambda e: e["path"])
    return entries


def verify_g_e2_2(
    repo: Path,
    commit1_sha: str,
    gate_dir: Path,
    docs: list[tuple[Path, Any]],
    cmd_receipts: list[tuple[Path, dict[str, Any]]],
) -> dict[str, Any]:
    errors: list[str] = []

    ancestry_v1_to_fg = git_is_ancestor(repo, LEGACY_V1_COMMIT, FULL_GATE_COMMIT)
    ancestry_fg_to_c1 = git_is_ancestor(repo, FULL_GATE_COMMIT, commit1_sha)
    if not ancestry_v1_to_fg:
        errors.append(f"{LEGACY_V1_COMMIT} is not an ancestor of {FULL_GATE_COMMIT}")
    if not ancestry_fg_to_c1:
        errors.append(f"{FULL_GATE_COMMIT} is not an ancestor of {commit1_sha}")

    # 1. Check PROVENANCE_VERIFY.json in gate_dir (either direct output of
    # verify_source_baseline.py --scope provenance or wrapped in a command receipt).
    prov_doc: dict[str, Any] | None = None
    prov_source_file: str | None = None
    for path, doc in docs:
        if isinstance(doc, dict) and doc.get("scope") == "provenance" and "provenance_checks_satisfied" in doc:
            prov_doc = doc
            prov_source_file = str(path)
            break
    if prov_doc is None:
        for path, rcpt in cmd_receipts:
            argv = [str(x) for x in rcpt.get("argv", [])]
            if any("verify_source_baseline.py" in a for a in argv) and "provenance" in argv:
                if rcpt.get("exit_code") != 0 or rcpt.get("timed_out") is True:
                    errors.append(
                        f"verify_source_baseline.py --scope provenance receipt failed: {path}"
                    )
                    continue
                ok_c, err_c = _receipt_commit_ok(rcpt, commit1_sha)
                if not ok_c and err_c:
                    errors.append(err_c)
                stdout_text, err_log = _resolve_log_text(
                    rcpt, "stdout", "stdout_path", "stdout_sha256", path, gate_dir, repo
                )
                if err_log or stdout_text is None:
                    errors.append(err_log or f"Missing stdout for provenance receipt {path}")
                    continue
                try:
                    prov_doc = json.loads(stdout_text)
                    prov_source_file = str(path)
                except Exception as exc:
                    errors.append(f"Failed to parse provenance stdout JSON in {path}: {exc}")
                break

    if prov_doc is None:
        errors.append(
            f"Missing PROVENANCE_VERIFY.json (from verify_source_baseline.py --scope provenance) in {gate_dir}"
        )
    else:
        if prov_doc.get("provenance_checks_satisfied") is not True:
            errors.append("PROVENANCE_VERIFY.json: provenance_checks_satisfied is not true")
        if prov_doc.get("legacy_gate_status") != "FAIL_PRESERVED":
            errors.append(
                f"PROVENANCE_VERIFY.json: legacy_gate_status={prov_doc.get('legacy_gate_status')!r} != 'FAIL_PRESERVED'"
            )
        if prov_doc.get("legacy_lib_allowlist_historical_hash_reproduced") is not True:
            errors.append("PROVENANCE_VERIFY.json: historical lib allowlist hash not reproduced")
        if prov_doc.get("legacy_lib_allowlist_still_fails_on_selected_baseline") is not True:
            errors.append("PROVENANCE_VERIFY.json: legacy lib allowlist must still fail on baseline")

    # 2. Independently verify all 16 Epoch v1 lineage files in Commit 1 against SELECTED_SOURCE_BASELINE.json.
    selected_v1 = json.loads(
        (repo / SELECTED_V1_BASELINE_REL).read_text(encoding="utf-8")
    )
    lineage_files: list[dict[str, Any]] = []
    lineage_paths: set[str] = set()
    for item in selected_v1["files"]:
        rel_path = item["path"]
        lineage_paths.add(rel_path)
        if not git_path_exists_in_commit(repo, commit1_sha, rel_path):
            errors.append(f"Epoch v1 lineage file missing from commit1: {rel_path}")
            continue
        blob_sha1 = git_text(repo, "rev-parse", f"{commit1_sha}:{rel_path}").strip()
        blob_data = git_bytes(repo, "show", f"{commit1_sha}:{rel_path}")
        actual_sha256 = sha256_bytes(blob_data)
        if actual_sha256 != item["sha256"] or blob_sha1 != item["git_blob"]:
            errors.append(
                f"Epoch v1 lineage file changed vs 472004029d in commit1: {rel_path} "
                f"(got {actual_sha256}, expected {item['sha256']})"
            )
        lineage_files.append(
            {
                "path": rel_path,
                "git_blob_sha1": blob_sha1,
                "sha256": actual_sha256,
                "bytes": len(blob_data),
                "matches_472004029": actual_sha256 == item["sha256"]
                and blob_sha1 == item["git_blob"],
            }
        )

    # 3. Verify legacy g3/h2 test files are byte-identical to Epoch v1 AND preserved snapshots.
    g3_h2_checks: dict[str, Any] = {}
    for rel_path, spec in LEGACY_G3_H2_PINS.items():
        c1_bytes = git_bytes(repo, "show", f"{commit1_sha}:{rel_path}")
        c1_sha = sha256_bytes(c1_bytes)
        snap_path = repo / spec["snapshot"]
        snap_ok = snap_path.is_file() and sha256_bytes(snap_path.read_bytes()) == spec["epoch_v1_sha256"]
        c1_ok = c1_sha == spec["epoch_v1_sha256"] and len(c1_bytes) == spec["epoch_v1_bytes"]
        if not c1_ok:
            errors.append(f"Legacy guard file {rel_path} mutated in commit1!")
        if not snap_ok:
            errors.append(f"Preserved snapshot {spec['snapshot']} missing or mutated!")
        g3_h2_checks[rel_path] = {
            "epoch_v1_sha256": spec["epoch_v1_sha256"],
            "commit1_sha256": c1_sha,
            "commit1_bytes": len(c1_bytes),
            "byte_identical_to_v1": c1_ok,
            "preserved_snapshot_matches": snap_ok,
            "legacy_gate_status": "FAIL_PRESERVED",
        }

    # 4. Enumerate 100% of crates/** diff from 472004029d..commit1.
    crates_delta = enumerate_crates_delta_since_full_gate(repo, commit1_sha)
    overlap = sorted(e["path"] for e in crates_delta if e["path"] in lineage_paths)
    if overlap:
        errors.append(f"crates/** delta overlaps the 16 immutable Epoch v1 lineage files: {overlap}")

    return {
        "gate_id": "G-E2-2",
        "status": "PASS" if not errors else "FAIL",
        "provenance_receipt_ref": prov_source_file,
        "ancestry_v1_to_472004029": ancestry_v1_to_fg,
        "ancestry_472004029_to_commit1": ancestry_fg_to_c1,
        "epoch_v1_lineage_files_verified_count": len(lineage_files),
        "legacy_g3_h2_checks": g3_h2_checks,
        "crates_delta_since_472004029_count": len(crates_delta),
        "crates_delta_overlap_with_16_lineage_files": overlap,
        "crates_delta_since_472004029": crates_delta,
        "errors": errors,
    }


def _match_test_receipt(
    rcpt: dict[str, Any], crate_name: str, test_binary: str
) -> bool:
    if rcpt.get("crate") == crate_name and rcpt.get("test_binary") == test_binary:
        return True
    argv = [str(x) for x in rcpt.get("argv", [])]
    if "test" not in argv or "--no-run" in argv:
        return False
    pkg = _extract_flag_value(argv, "-p", "--package")
    tst = _extract_flag_value(argv, None, "--test")
    return pkg == crate_name and tst == test_binary


def verify_g_e2_3(
    repo: Path,
    commit1_sha: str,
    gate_dir: Path,
    cmd_receipts: list[tuple[Path, dict[str, Any]]],
) -> dict[str, Any]:
    errors: list[str] = []
    binary_results: list[dict[str, Any]] = []
    constructor_delta_payloads: list[dict[str, Any]] = []

    for crate_name, test_binary, baseline_ignored, source_rel in REQUIRED_G_E2_3_BINARIES:
        # Check source in Commit 1 for newly added #[ignore] attributes.
        source_ignore_count: int | None = None
        if not git_path_exists_in_commit(repo, commit1_sha, source_rel):
            errors.append(f"Required test source missing in commit1: {source_rel}")
        else:
            src_text = git_text(repo, "show", f"{commit1_sha}:{source_rel}")
            source_ignore_count = len(re.findall(r"#\s*\[\s*ignore\b", src_text))
            if source_ignore_count > baseline_ignored:
                errors.append(
                    f"Newly ignored test attribute detected in {source_rel}: "
                    f"{source_ignore_count} > baseline {baseline_ignored}"
                )

        matched = [
            (p, r) for p, r in cmd_receipts if _match_test_receipt(r, crate_name, test_binary)
        ]
        if not matched:
            errors.append(f"Missing command receipt for {crate_name}::{test_binary}")
            binary_results.append(
                {
                    "crate": crate_name,
                    "test_binary": test_binary,
                    "status": "FAIL",
                    "reason": "missing_receipt",
                }
            )
            continue

        # Take the last matched receipt (deterministic order by path) if multiple exist.
        rcpt_path, rcpt = matched[-1]
        bin_errors: list[str] = []
        argv = [str(x) for x in rcpt.get("argv", [])]
        if "--locked" not in argv:
            bin_errors.append("missing --locked flag")
        if rcpt.get("exit_code") != 0:
            bin_errors.append(f"exit_code={rcpt.get('exit_code')}")
        if rcpt.get("timed_out") is True:
            bin_errors.append("timed_out=true")
        ok_c, err_c = _receipt_commit_ok(rcpt, commit1_sha)
        if not ok_c and err_c:
            bin_errors.append(err_c)

        stdout_text, err_out = _resolve_log_text(
            rcpt, "stdout", "stdout_path", "stdout_sha256", rcpt_path, gate_dir, repo
        )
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
            bin_errors.append("no Rust 'test result:' summary line found in stdout")
        if not all_ok_lines:
            bin_errors.append("non-ok 'test result:' line present")
        if total_passed <= 0:
            bin_errors.append("0 passed tests")
        if total_failed != 0:
            bin_errors.append(f"{total_failed} failed tests")
        if total_filtered != 0:
            bin_errors.append(f"{total_filtered} filtered-out tests (must run full binary)")
        newly_ignored = max(0, total_ignored - baseline_ignored)
        if newly_ignored > 0:
            bin_errors.append(
                f"{newly_ignored} newly ignored tests (observed {total_ignored} > baseline {baseline_ignored})"
            )

        if test_binary == "epoch_v2_constructor_delta_contracts":
            for line in stdout_text.splitlines():
                if "EPOCH_V2_CONSTRUCTOR_DELTA " in line:
                    json_part = line.split("EPOCH_V2_CONSTRUCTOR_DELTA ", 1)[1].strip()
                    try:
                        constructor_delta_payloads.append(json.loads(json_part))
                    except Exception as exc:
                        bin_errors.append(f"invalid EPOCH_V2_CONSTRUCTOR_DELTA JSON: {exc}")
            phases = {p.get("phase"): p for p in constructor_delta_payloads}
            if "constructor_new" not in phases:
                bin_errors.append(
                    "missing EPOCH_V2_CONSTRUCTOR_DELTA constructor_new JSON witness (run with -- --nocapture)"
                )
            else:
                p_new = phases["constructor_new"]
                if p_new.get("constructor_jvp_calls") != 0:
                    bin_errors.append("constructor_new jvp_calls != 0")
                if not (isinstance(p_new.get("constructor_alloc_count"), int) and p_new["constructor_alloc_count"] > 0):
                    bin_errors.append("constructor_new alloc_count must be > 0")
                if p_new.get("setup_memory_equivalence_with_v1_claimed") is not False:
                    bin_errors.append("constructor_new must set setup_memory_equivalence_with_v1_claimed=false")
            if "prewarmed_shipped_hot_loop" not in phases:
                bin_errors.append(
                    "missing EPOCH_V2_CONSTRUCTOR_DELTA prewarmed_shipped_hot_loop JSON witness"
                )
            else:
                p_hot = phases["prewarmed_shipped_hot_loop"]
                if p_hot.get("hot_loop_alloc_count") != 0:
                    bin_errors.append("prewarmed_shipped_hot_loop hot_loop_alloc_count != 0")
                if not (isinstance(p_hot.get("setup_alloc_count"), int) and p_hot["setup_alloc_count"] > 0):
                    bin_errors.append("prewarmed_shipped_hot_loop setup_alloc_count must be > 0")
                if p_hot.get("setup_memory_equivalence_with_v1_claimed") is not False:
                    bin_errors.append("prewarmed_shipped_hot_loop must set setup_memory_equivalence_with_v1_claimed=false")

        if bin_errors:
            errors.extend(f"{crate_name}::{test_binary}: {e}" for e in bin_errors)
        binary_results.append(
            {
                "crate": crate_name,
                "test_binary": test_binary,
                "receipt_path": str(rcpt_path),
                "exit_code": rcpt.get("exit_code"),
                "passed": total_passed,
                "failed": total_failed,
                "ignored": total_ignored,
                "baseline_ignored": baseline_ignored,
                "newly_ignored": newly_ignored,
                "filtered_out": total_filtered,
                "source_ignore_attr_count": source_ignore_count,
                "status": "PASS" if not bin_errors else "FAIL",
                "errors": bin_errors,
            }
        )

    passed_binaries = sum(1 for r in binary_results if r["status"] == "PASS")
    return {
        "gate_id": "G-E2-3",
        "status": "PASS" if not errors and passed_binaries == len(REQUIRED_G_E2_3_BINARIES) else "FAIL",
        "required_binary_count": len(REQUIRED_G_E2_3_BINARIES),
        "passed_binary_count": passed_binaries,
        "binaries": binary_results,
        "constructor_delta_witnesses": constructor_delta_payloads,
        "errors": errors,
    }


def _match_build_receipt(rcpt: dict[str, Any], spec: dict[str, Any]) -> bool:
    if rcpt.get("build_id") == spec["id"]:
        return True
    argv = [str(x) for x in rcpt.get("argv", [])]
    is_compile = ("check" in argv) or ("build" in argv) or ("test" in argv and "--no-run" in argv)
    if not is_compile:
        return False
    pkg = _extract_flag_value(argv, "-p", "--package")
    if pkg != spec["crate"]:
        return False
    feats = _extract_features(argv)
    has_no_default = "--no-default-features" in argv
    has_all_features = "--all-features" in argv
    has_all_targets = "--all-targets" in argv
    kind = spec["kind"]
    if kind == "no_default_features":
        return has_no_default and not feats and not has_all_features
    if kind == "single_feature":
        return feats == [spec["feature"]] and not has_all_features
    if kind == "all_features":
        return has_all_features
    if kind == "all_targets":
        return has_all_targets
    return False


def verify_g_e2_4(
    repo: Path,
    commit1_sha: str,
    gate_dir: Path,
    docs: list[tuple[Path, Any]],
    cmd_receipts: list[tuple[Path, dict[str, Any]]],
    ast_mod: Any,
) -> dict[str, Any]:
    errors: list[str] = []
    build_results: list[dict[str, Any]] = []

    for spec in REQUIRED_G_E2_4_BUILDS:
        matched = [(p, r) for p, r in cmd_receipts if _match_build_receipt(r, spec)]
        if not matched:
            errors.append(f"Missing build receipt for {spec['id']}")
            build_results.append(
                {
                    "id": spec["id"],
                    "crate": spec["crate"],
                    "status": "FAIL",
                    "reason": "missing_receipt",
                }
            )
            continue
        rcpt_path, rcpt = matched[-1]
        b_errors: list[str] = []
        argv = [str(x) for x in rcpt.get("argv", [])]
        if "--locked" not in argv:
            b_errors.append("missing --locked flag")
        if rcpt.get("exit_code") != 0:
            b_errors.append(f"exit_code={rcpt.get('exit_code')}")
        if rcpt.get("timed_out") is True:
            b_errors.append("timed_out=true")
        ok_c, err_c = _receipt_commit_ok(rcpt, commit1_sha)
        if not ok_c and err_c:
            b_errors.append(err_c)
        if b_errors:
            errors.extend(f"{spec['id']}: {e}" for e in b_errors)
        build_results.append(
            {
                "id": spec["id"],
                "crate": spec["crate"],
                "receipt_path": str(rcpt_path),
                "exit_code": rcpt.get("exit_code"),
                "status": "PASS" if not b_errors else "FAIL",
                "errors": b_errors,
            }
        )

    # Verify AST self-test receipt + independent live parse of Commit 1's lib.rs.
    c1_lib_bytes = git_bytes(repo, "show", f"{commit1_sha}:{LIB_RS_REL}")
    live_manifest = ast_mod.build_manifest(c1_lib_bytes, LIB_RS_REL)
    live_summary = live_manifest["summary"]
    for key, exp_val in EXPECTED_LIB_RS_COUNTS.items():
        if live_summary.get(key) != exp_val:
            errors.append(
                f"Live lib.rs AST summary mismatch: {key}={live_summary.get(key)} != expected {exp_val}"
            )

    self_test_doc: dict[str, Any] | None = None
    self_test_ref: str | None = None
    for path, doc in docs:
        if isinstance(doc, dict) and doc.get("schema") == ast_mod.SELF_TEST_SCHEMA:
            self_test_doc = doc
            self_test_ref = str(path)
            break
    if self_test_doc is None:
        for path, rcpt in cmd_receipts:
            argv = [str(x) for x in rcpt.get("argv", [])]
            if any("extract_lib_rs_ast_manifest.py" in a for a in argv) and "--self-test" in argv:
                if rcpt.get("exit_code") != 0:
                    errors.append(f"extract_lib_rs_ast_manifest.py --self-test failed: {path}")
                    continue
                stdout_text, err_log = _resolve_log_text(
                    rcpt, "stdout", "stdout_path", "stdout_sha256", path, gate_dir, repo
                )
                if err_log or stdout_text is None:
                    errors.append(err_log or f"missing stdout for AST self-test receipt {path}")
                    continue
                try:
                    self_test_doc = json.loads(stdout_text)
                    self_test_ref = str(path)
                except Exception as exc:
                    errors.append(f"invalid AST self-test stdout JSON in {path}: {exc}")
                break

    required_controls = (
        "positive_whitespace_and_formatting_rewrap",
        "negative_delete_public_pub_use_symbol",
        "negative_downgrade_pub_mod_to_private_mod",
        "negative_add_undocumented_research_gates_cfg",
    )
    if self_test_doc is None:
        errors.append(
            f"Missing extract_lib_rs_ast_manifest.py --self-test receipt in {gate_dir}"
        )
    else:
        if self_test_doc.get("all_controls_passed") is not True:
            errors.append("AST self-test receipt: all_controls_passed is not true")
        controls = self_test_doc.get("controls", {})
        for ctrl in required_controls:
            if not isinstance(controls, dict) or controls.get(ctrl, {}).get("passed") is not True:
                errors.append(f"AST self-test control failed or missing: {ctrl}")
        if self_test_doc.get("baseline_raw_sha256") != live_manifest["raw_sha256"]:
            errors.append(
                "AST self-test baseline_raw_sha256 does not match Commit 1 src/lib.rs"
            )
        if (
            self_test_doc.get("baseline_canonical_items_sha256")
            != live_manifest["canonical_items_sha256"]
        ):
            errors.append(
                "AST self-test baseline_canonical_items_sha256 does not match Commit 1 src/lib.rs"
            )

    passed_builds = sum(1 for b in build_results if b["status"] == "PASS")
    return {
        "gate_id": "G-E2-4",
        "status": "PASS" if not errors and passed_builds == len(REQUIRED_G_E2_4_BUILDS) else "FAIL",
        "required_build_count": len(REQUIRED_G_E2_4_BUILDS),
        "passed_build_count": passed_builds,
        "builds": build_results,
        "ast_self_test_receipt_ref": self_test_ref,
        "live_lib_rs_raw_sha256": live_manifest["raw_sha256"],
        "live_lib_rs_canonical_items_sha256": live_manifest["canonical_items_sha256"],
        "live_lib_rs_summary": live_summary,
        "errors": errors,
    }


def verify_g_e2_5(repo: Path, commit1_sha: str) -> dict[str, Any]:
    errors: list[str] = []
    if not git_path_exists_in_commit(repo, commit1_sha, OWNER_DECISION_REL):
        return {
            "gate_id": "G-E2-5",
            "status": "FAIL",
            "errors": [f"Missing {OWNER_DECISION_REL} in Commit 1"],
        }
    od = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
    non_conflation_required = {
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "mol_r1_closed_by_epoch_v2": False,
        "coverage_closed_by_epoch_v2": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": False,
        "official_tag_or_release_created": False,
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
    }
    observed: dict[str, Any] = {}
    for key, expected in non_conflation_required.items():
        val = od.get(key)
        observed[key] = val
        if val is not expected:
            errors.append(
                f"Non-conflation field {key}={val!r} in {OWNER_DECISION_REL}, expected {expected!r}"
            )
    if od.get("legacy_epoch_v1_reporting_status_post_cutover") != LEGACY_V1_STATUS_POST_CUTOVER:
        errors.append("Missing or mismatched legacy_epoch_v1_reporting_status_post_cutover")

    return {
        "gate_id": "G-E2-5",
        "status": "PASS" if not errors else "FAIL",
        "non_conflation_fields": observed,
        "errors": errors,
    }


def run_precutover_verification(
    repo: Path, commit1_ref: str, gate_dir: Path
) -> dict[str, Any]:
    ast_mod = load_ast_module()
    commit1_sha, commit1_tree = resolve_commit(repo, commit1_ref)
    docs = discover_gate_json_docs(gate_dir)
    cmd_receipts = extract_command_receipts(docs)

    g1 = verify_g_e2_1(repo, commit1_sha)
    g2 = verify_g_e2_2(repo, commit1_sha, gate_dir, docs, cmd_receipts)
    g3 = verify_g_e2_3(repo, commit1_sha, gate_dir, cmd_receipts)
    g4 = verify_g_e2_4(repo, commit1_sha, gate_dir, docs, cmd_receipts, ast_mod)
    g5 = verify_g_e2_5(repo, commit1_sha)

    gates = {
        "G-E2-1": g1,
        "G-E2-2": g2,
        "G-E2-3": g3,
        "G-E2-4": g4,
        "G-E2-5": g5,
    }
    all_pass = all(g["status"] == "PASS" for g in gates.values())

    return {
        "schema": "vigilode.epoch-v2.precutover-summary.v1",
        "owner_decision_id": OWNER_DECISION_ID,
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "repo": str(repo),
        "gate_dir": str(gate_dir),
        "commit1_sha": commit1_sha,
        "commit1_tree": commit1_tree,
        "overall_status": "PASS" if all_pass else "FAIL",
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "mol_r1_closed_by_epoch_v2": False,
        "coverage_closed_by_epoch_v2": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": False,
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "gates": gates,
    }


EPOCH_V2_SOURCE_BASELINE_CONTRACTS_RS = r'''//! Dual-Epoch v2 active source-identity and `src/lib.rs` AST symbol-export
//! guard (owner decision `OD-REL-EPOCH-V2-20261206`).
//!
//! Works directly from the filesystem relative to `CARGO_MANIFEST_DIR` (zero
//! `git` subprocess calls), so verification succeeds identically inside
//! git-less restored release archives. Preserves legacy Epoch v1 `g3`/`h2`
//! test files and snapshots completely untouched (VR2-A no-repin compliance).

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

const BASELINE_REL: &str =
    "research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json";
const LIB_MANIFEST_REL: &str =
    "research/vigilode_release/20261206_owner_decisions/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json";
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
fn epoch_v2_baseline_files_and_legacy_g3_h2_pins_match_filesystem() {
    let root = workspace_root();
    let baseline_bytes = std::fs::read(root.join(BASELINE_REL))
        .unwrap_or_else(|e| panic!("failed to read {BASELINE_REL}: {e}"));
    let baseline: Value =
        serde_json::from_slice(&baseline_bytes).expect("valid SELECTED_EPOCH_V2_BASELINE.json");

    assert_eq!(
        baseline["schema"].as_str(),
        Some("vigilode.source-baseline.epoch-v2.v1")
    );
    assert_eq!(
        baseline["owner_decision_id"].as_str(),
        Some("OD-REL-EPOCH-V2-20261206")
    );
    assert_eq!(
        baseline["legacy_v1_status"].as_str(),
        Some("HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206")
    );
    assert_eq!(baseline["vr2a_no_repin_preserved"].as_bool(), Some(true));
    assert_eq!(baseline["legacy_g3_h2_modified"].as_bool(), Some(false));
    assert_eq!(
        baseline["semantic_equivalence_claimed"].as_bool(),
        Some(false)
    );
    assert_eq!(
        baseline["cost_memory_api_equivalence_claimed"].as_bool(),
        Some(false)
    );
    assert_eq!(
        baseline["mol_r1_closed_by_epoch_v2"].as_bool(),
        Some(false)
    );
    assert_eq!(
        baseline["coverage_closed_by_epoch_v2"].as_bool(),
        Some(false)
    );
    assert_eq!(baseline["original_G0_achieved"].as_bool(), Some(false));
    assert_eq!(baseline["g0_requalified"].as_bool(), Some(false));
    assert_eq!(
        baseline["production_default_changed"].as_bool(),
        Some(false)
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

    // 2. Verify 100% of enumerated crates/** delta files since 472004029d directly from filesystem.
    let delta = baseline["crates_delta_since_472004029"]
        .as_array()
        .expect("crates_delta_since_472004029 array");
    assert!(
        !delta.is_empty(),
        "crates_delta_since_472004029 must enumerate all changed crates/** files"
    );
    for entry in delta {
        let rel = entry["path"].as_str().expect("delta path");
        let deleted = entry["deleted"].as_bool().unwrap_or(false);
        let full = root.join(rel);
        if deleted {
            assert!(!full.exists(), "deleted crates file unexpectedly exists: {rel}");
            continue;
        }
        let exp_sha = entry["sha256"].as_str().expect("delta sha256");
        let exp_bytes = entry["bytes"].as_u64().expect("delta bytes") as usize;
        let data = std::fs::read(&full)
            .unwrap_or_else(|e| panic!("failed to read crates delta file {rel}: {e}"));
        assert_eq!(data.len(), exp_bytes, "byte length mismatch on {rel}");
        assert_eq!(sha256_hex(&data), exp_sha, "SHA-256 mismatch on {rel}");
    }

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
        assert_eq!(live, snap, "legacy test differs from preserved snapshot: {rel}");
    }
}

#[test]
fn epoch_v2_lib_rs_ast_symbol_export_manifest_matches_independently() {
    let root = workspace_root();
    let manifest_bytes = std::fs::read(root.join(LIB_MANIFEST_REL))
        .unwrap_or_else(|e| panic!("failed to read {LIB_MANIFEST_REL}: {e}"));
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .expect("valid LIB_RS_SYMBOL_EXPORT_MANIFEST.json");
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

    let total_mods = actual_items.iter().filter(|it| it.item_kind == "mod").count();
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

#[test]
fn epoch_v2_rust_ast_parser_positive_and_negative_controls() {
    let root = workspace_root();
    let source = std::fs::read_to_string(root.join(LIB_RS_REL)).expect("read src/lib.rs");
    let baseline = parse_lib_rs_items(&source).expect("parse baseline");
    let baseline_digest = canonical_items_sha256(&baseline);

    // Positive control: whitespace, comment, and #[cfg] spacing re-wrap -> 0 tuple diffs.
    let rewrapped = format!(
        "// Positive-control header\n/* nested /* block */ comment */\n{}",
        source
            .replace(
                "#[cfg(feature = \"research-gates\")]",
                "#[cfg(  feature =  \"research-gates\"  )]",
            )
            .replace("pub mod mol;", "pub   mod\n    mol ;")
    );
    assert_ne!(sha256_hex(rewrapped.as_bytes()), sha256_hex(source.as_bytes()));
    let rewrapped_items = parse_lib_rs_items(&rewrapped).expect("parse rewrapped");
    assert_eq!(rewrapped_items, baseline);
    assert_eq!(canonical_items_sha256(&rewrapped_items), baseline_digest);

    // Negative control 1: deleting a public `pub use` symbol is detected.
    let neg1 = source.replacen("integrate_adaptive,", "", 1);
    assert_ne!(neg1, source);
    let neg1_items = parse_lib_rs_items(&neg1).expect("parse neg1");
    assert_ne!(neg1_items, baseline);
    assert_eq!(neg1_items.len() + 1, baseline.len());
    assert!(!neg1_items.iter().any(|it| {
        it.item_kind == "pub_use" && it.canonical_path == "integrate::integrate_adaptive"
    }));

    // Negative control 2: downgrading `pub mod` to private `mod` is detected.
    let neg2 = source.replacen("pub mod mol;", "mod mol;", 1);
    assert_ne!(neg2, source);
    let neg2_items = parse_lib_rs_items(&neg2).expect("parse neg2");
    assert_ne!(neg2_items, baseline);
    assert!(neg2_items.iter().any(|it| {
        it.item_kind == "mod" && it.canonical_path == "mol" && it.visibility == "private"
    }));

    // Negative control 3: adding undocumented `#[cfg(feature = "research-gates")]` is detected.
    let neg3 = source.replacen(
        "pub mod mol;",
        "#[cfg(feature = \"research-gates\")]\npub mod mol;",
        1,
    );
    assert_ne!(neg3, source);
    let neg3_items = parse_lib_rs_items(&neg3).expect("parse neg3");
    assert_ne!(neg3_items, baseline);
    assert!(neg3_items.iter().any(|it| {
        it.item_kind == "mod"
            && it.canonical_path == "mol"
            && it.cfg_predicate.as_deref() == Some(RESEARCH_GATES_CFG)
    }));
}
'''


def materialize_cutover(repo: Path, commit1_ref: str, gate_dir: Path) -> int:
    commit1_sha, commit1_tree = resolve_commit(repo, commit1_ref)
    head_sha = git_text(repo, "rev-parse", "HEAD").strip()
    if head_sha != commit1_sha:
        print(
            f"ERROR: --materialize-cutover requires git rev-parse HEAD == commit1 "
            f"(HEAD={head_sha}, commit1={commit1_sha})",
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

    # Require live precutover verification to PASS on exact Commit 1.
    summary = run_precutover_verification(repo, commit1_sha, gate_dir)
    if summary["overall_status"] != "PASS":
        print(
            "ERROR: --materialize-cutover REFUSED because --verify-precutover failed on "
            f"{commit1_sha}:",
            file=sys.stderr,
        )
        print(json.dumps(summary, indent=2), file=sys.stderr)
        return 1

    # Also verify pre-existing G_E2_PRECUTOVER_SUMMARY.json in gate_dir if present.
    existing_summary_path = gate_dir / "G_E2_PRECUTOVER_SUMMARY.json"
    if existing_summary_path.is_file():
        existing = json.loads(existing_summary_path.read_text(encoding="utf-8"))
        if existing.get("overall_status") != "PASS" or existing.get("commit1_sha") != commit1_sha:
            print(
                f"ERROR: existing {existing_summary_path} does not show PASS on {commit1_sha}",
                file=sys.stderr,
            )
            return 1

    ast_mod = load_ast_module()
    od = json.loads(git_text(repo, "show", f"{commit1_sha}:{OWNER_DECISION_REL}"))
    migration_spec = json.loads(
        (repo / EPOCH_MIGRATION_SPEC_REL).read_text(encoding="utf-8")
    )
    v1_map = {
        entry["path"]: entry for entry in migration_spec.get("file_lineage_mapping", [])
    }

    # 1. Materialize LIB_RS_SYMBOL_EXPORT_MANIFEST.json
    c1_lib_bytes = git_bytes(repo, "show", f"{commit1_sha}:{LIB_RS_REL}")
    lib_manifest = ast_mod.build_manifest(c1_lib_bytes, LIB_RS_REL)
    lib_manifest_path = repo / CUTOVER_LIB_MANIFEST_REL
    lib_manifest_path.parent.mkdir(parents=True, exist_ok=True)
    lib_manifest_path.write_text(
        json.dumps(lib_manifest, indent=2) + "\n", encoding="utf-8"
    )

    # 2. Materialize SELECTED_EPOCH_V2_BASELINE.json
    selected_v1 = json.loads(
        (repo / SELECTED_V1_BASELINE_REL).read_text(encoding="utf-8")
    )
    epoch_v1_lineage_files: list[dict[str, Any]] = []
    for item in selected_v1["files"]:
        rel_path = item["path"]
        blob_sha1 = git_text(repo, "rev-parse", f"{commit1_sha}:{rel_path}").strip()
        blob_data = git_bytes(repo, "show", f"{commit1_sha}:{rel_path}")
        v1_entry = v1_map.get(rel_path, {})
        legacy_v1 = v1_entry.get("legacy_v1", {})
        epoch_v1_lineage_files.append(
            {
                "path": rel_path,
                "git_blob_sha1": blob_sha1,
                "sha256": sha256_bytes(blob_data),
                "bytes": len(blob_data),
                "changed_from_v1": bool(v1_entry.get("changed_from_v1", False)),
                "legacy_v1_git_blob_sha1": legacy_v1.get("git_blob_sha1"),
                "legacy_v1_sha256": legacy_v1.get("sha256"),
                "legacy_v1_bytes": legacy_v1.get("bytes"),
            }
        )

    crates_delta = summary["gates"]["G-E2-2"]["crates_delta_since_472004029"]

    selected_v2 = {
        "schema": "vigilode.source-baseline.epoch-v2.v1",
        "owner_decision_id": OWNER_DECISION_ID,
        "owner_decision_ref": OWNER_DECISION_REL,
        "epoch_id": "epoch-v2",
        "supersedes_epoch": f"epoch-v1@{LEGACY_V1_COMMIT}",
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "selected_code_baseline_commit": commit1_sha,
        "selected_code_baseline_tree": commit1_tree,
        "full_gate_reference_commit": FULL_GATE_COMMIT,
        "legacy_v1_last_sentinel_commit": LEGACY_V1_COMMIT,
        "legacy_v1_status": LEGACY_V1_STATUS_POST_CUTOVER,
        "lib_rs_symbol_export_manifest_ref": CUTOVER_LIB_MANIFEST_REL,
        "lib_rs_raw_sha256": lib_manifest["raw_sha256"],
        "lib_rs_canonical_items_sha256": lib_manifest["canonical_items_sha256"],
        "lib_rs_summary": lib_manifest["summary"],
        "vr2a_no_repin_preserved": True,
        "legacy_g3_h2_modified": False,
        "semantic_equivalence_claimed": False,
        "cost_memory_api_equivalence_claimed": False,
        "mol_r1_closed_by_epoch_v2": False,
        "coverage_closed_by_epoch_v2": False,
        "original_G0_achieved": False,
        "g0_requalified": False,
        "production_default_changed": False,
        "official_tag_or_release_created": False,
        "release_posture": "HOLD",
        "precutover_gates_passed": {
            gid: summary["gates"][gid]["status"] for gid in ("G-E2-1", "G-E2-2", "G-E2-3", "G-E2-4", "G-E2-5")
        },
        "acknowledged_non_equivalences": od["acknowledged_non_equivalences"],
        "legacy_original_tests": LEGACY_G3_H2_PINS,
        "epoch_v1_lineage_files": epoch_v1_lineage_files,
        "crates_delta_since_472004029_count": len(crates_delta),
        "crates_delta_since_472004029": crates_delta,
    }
    baseline_path = repo / CUTOVER_BASELINE_REL
    baseline_path.write_text(
        json.dumps(selected_v2, indent=2) + "\n", encoding="utf-8"
    )

    # 3. Materialize crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs
    test_path = repo / CUTOVER_TEST_REL
    test_path.write_text(EPOCH_V2_SOURCE_BASELINE_CONTRACTS_RS, encoding="utf-8")

    result = {
        "action": "materialize_cutover",
        "status": "MATERIALIZED_READY_FOR_COMMIT_2",
        "owner_decision_id": OWNER_DECISION_ID,
        "selected_code_baseline_commit": commit1_sha,
        "selected_code_baseline_tree": commit1_tree,
        "materialized_files": [
            {
                "path": CUTOVER_LIB_MANIFEST_REL,
                "sha256": sha256_bytes(lib_manifest_path.read_bytes()),
                "bytes": lib_manifest_path.stat().st_size,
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
    mode.add_argument(
        "--verify-precutover",
        action="store_true",
        help="Verify gates G-E2-1..G-E2-5 on Commit 1 and write summary JSON",
    )
    mode.add_argument(
        "--materialize-cutover",
        action="store_true",
        help="Materialize Epoch v2 cutover files on clean HEAD == Commit 1 after all 5 gates pass",
    )
    ap.add_argument("--repo", type=Path, required=True, help="Path to git worktree")
    ap.add_argument(
        "--commit1",
        required=True,
        help="Commit 1 SHA (or HEAD for --verify-precutover)",
    )
    ap.add_argument(
        "--gate-dir",
        type=Path,
        required=True,
        help="Directory containing raw G-E2-2/G-E2-3/G-E2-4 command receipts",
    )
    ap.add_argument(
        "--output",
        type=Path,
        help="Output path for G_E2_PRECUTOVER_SUMMARY.json (used with --verify-precutover)",
    )
    args = ap.parse_args(argv)
    repo = args.repo.resolve()
    gate_dir = args.gate_dir.resolve()

    if args.verify_precutover:
        summary = run_precutover_verification(repo, args.commit1, gate_dir)
        text = json.dumps(summary, indent=2) + "\n"
        if args.output is not None:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(text, encoding="utf-8")
        print(text, end="")
        return 0 if summary["overall_status"] == "PASS" else 1

    return materialize_cutover(repo, args.commit1, gate_dir)


if __name__ == "__main__":
    sys.exit(main())
