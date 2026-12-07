#!/usr/bin/env python3
"""Generate Commit 2 Dual-Epoch v2 cutover artifacts ONLY after G-E2-1..G-E2-5 pass on Commit 1.

Refuses to run unless --gates-result has all_five_gates_passed == True and
code_commit matches the resolved --code-commit (Commit 1).

Generates exactly 3 Commit 2 artifacts:
1. research/vigilode_release/20261206_next/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json
2. research/vigilode_release/20261206_next/source_pins/SELECTED_EPOCH_V2_BASELINE.json
3. crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from typing import Any

sys.dont_write_bytecode = True

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import extract_and_verify_lib_rs_ast as lib_ast  # noqa: E402


EXPECTED_DECISION_ID = "OD-REL-EPOCH-V2-20261206"
SUPERSEDES_EPOCH = "epoch-v1@9daf78fdb5e76db0b5ecb522c0fef86b3027e01f"
LEGACY_472004029_COMMIT = "472004029d72fbf2b9d6fd2f0ff73c1b5ec2ea7a"
EXPECTED_REPORTING_STATUS = (
    "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD-REL-EPOCH-V2-20261206"
)

OWNER_DECISION_REL = (
    "research/vigilode_release/20261206_next/source_pins/OWNER_DECISION_DUAL_EPOCH_V2.json"
)
SELECTED_BASELINE_REL = (
    "research/vigilode_release/20261206_next/source_pins/SELECTED_EPOCH_V2_BASELINE.json"
)
LIB_MANIFEST_REL = (
    "research/vigilode_release/20261206_next/source_pins/LIB_RS_SYMBOL_EXPORT_MANIFEST.json"
)
CUTOVER_TEST_REL = (
    "crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs"
)
LIB_RS_REL = "crates/rodas5p-integrators/src/lib.rs"

LEGACY_G3_SHA256 = "d4205e029680c4cb8a9b68a2b3339f36299463e750363a0d7183b4af8a7f1c46"
LEGACY_H2_SHA256 = "a1d6dc6d8e604dfab0444c85bea557a74232548a51b46ac9dd0211a6a8f0188e"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def git_output(worktree: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", *args], cwd=worktree)


def render_rust_contract_test(
    *,
    code_baseline_commit: str,
    code_baseline_tree: str,
    selected_baseline_sha256: str,
    lib_manifest_sha256: str,
    owner_decision_sha256: str,
    lib_rs_raw_sha256: str,
    canonical_tuples_sha256: str,
    core_16_count: int,
    adjacent_count: int,
    mod_count: int,
    pub_mod_count: int,
    priv_mod_count: int,
    pub_use_count: int,
) -> str:
    """Render rustfmt-clean, Clippy -D warnings-clean, #![forbid(unsafe_code)] Rust test."""
    text = f"""//! Epoch v2 source-identity guard (Owner Decision `{EXPECTED_DECISION_ID}`).
//!
//! This test verifies the Dual-Epoch v2 baseline pinned from Commit 1 and works
//! identically inside Git worktrees and git-less restored source archives.
//!
//! Non-replacement and non-conflation notice:
//! - This test does NOT replace `ppsw1_6b_contracts::g3_protected_sources_are_byte_identical`
//!   or `ptsw2b_contracts::h2_protected_sources_are_byte_identical` (both remain untouched).
//! - This test does NOT claim semantic, setup, cost, memory, or default-API-visibility
//!   equivalence between Epoch v1 and Epoch v2.
//! - This test does NOT claim frozen MOL convergence PASS, workspace coverage PASS, or
//!   original `G0` qualification, and does NOT change production defaults.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{{Path, PathBuf}};

use serde_json::Value;
use sha2::{{Digest, Sha256}};

const DECISION_ID: &str = "{EXPECTED_DECISION_ID}";
const V1_STATUS: &str = "{EXPECTED_REPORTING_STATUS}";
const BASELINE_COMMIT: &str = "{code_baseline_commit}";
const BASELINE_TREE: &str = "{code_baseline_tree}";
const BASELINE_SHA: &str = "{selected_baseline_sha256}";
const MANIFEST_SHA: &str = "{lib_manifest_sha256}";
const DECISION_SHA: &str = "{owner_decision_sha256}";
const LIB_RS_SHA: &str = "{lib_rs_raw_sha256}";
const TUPLES_SHA: &str = "{canonical_tuples_sha256}";
const LEGACY_G3_SHA: &str = "{LEGACY_G3_SHA256}";
const LEGACY_H2_SHA: &str = "{LEGACY_H2_SHA256}";

const SOURCE_PINS_DIR: &str = "research/vigilode_release/20261206_next/source_pins";
const FRG_ORIG_DIR: &str = "research/vigilode_release/20261206_frg/source_pins/original_tests";

const CORE_16_COUNT: usize = {core_16_count};
const ADJACENT_COUNT: usize = {adjacent_count};
const MOD_COUNT: usize = {mod_count};
const PUB_MOD_COUNT: usize = {pub_mod_count};
const PRIV_MOD_COUNT: usize = {priv_mod_count};
const PUB_USE_COUNT: usize = {pub_use_count};

fn workspace_root() -> PathBuf {{
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = crate_dir.parent().expect("crate parent");
    let root = crates_dir.parent().expect("workspace root");
    root.to_path_buf()
}}

fn bytes_to_hex(digest: &[u8]) -> String {{
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &byte in digest {{
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }}
    out
}}

fn sha256_hex(bytes: &[u8]) -> String {{
    let digest = Sha256::digest(bytes);
    bytes_to_hex(digest.as_slice())
}}

fn read_bytes(path: &Path) -> Vec<u8> {{
    let display = path.display();
    let res = fs::read(path);
    res.unwrap_or_else(|e| panic!("read {{display}}: {{e}}"))
}}

fn read_pinned_json(path: &Path, expected: &str) -> Value {{
    let bytes = read_bytes(path);
    let got = sha256_hex(&bytes);
    let display = path.display();
    assert_eq!(got, expected, "JSON hash drift: {{display}}");
    let parsed: Result<Value, _> = serde_json::from_slice(&bytes);
    parsed.unwrap_or_else(|e| panic!("JSON {{display}}: {{e}}"))
}}

fn json_str<'a>(obj: &'a Value, key: &str) -> &'a str {{
    let val = obj[key].as_str();
    val.unwrap_or_else(|| panic!("missing str {{key}}"))
}}

fn json_bool(obj: &Value, key: &str) -> bool {{
    let val = obj[key].as_bool();
    val.unwrap_or_else(|| panic!("missing bool {{key}}"))
}}

fn json_u64(obj: &Value, key: &str) -> u64 {{
    let val = obj[key].as_u64();
    val.unwrap_or_else(|| panic!("missing u64 {{key}}"))
}}

fn json_arr<'a>(obj: &'a Value, key: &str) -> &'a [Value] {{
    let val = obj[key].as_array();
    val.unwrap_or_else(|| panic!("missing array {{key}}"))
}}

fn verify_entry(root: &Path, row: &Value, seen: &mut BTreeSet<String>) {{
    let rel = json_str(row, "path");
    assert!(seen.insert(rel.to_owned()), "dup: {{rel}}");
    let full = root.join(rel);
    let deleted = row["deleted"].as_bool().unwrap_or(false);
    if deleted {{
        assert!(!full.exists(), "deleted exists: {{rel}}");
        return;
    }}
    let exp_sha = json_str(row, "sha256");
    let exp_len = json_u64(row, "bytes");
    let bytes = read_bytes(&full);
    let got_len = u64::try_from(bytes.len()).expect("len u64");
    assert_eq!(got_len, exp_len, "size drift: {{rel}}");
    let got_sha = sha256_hex(&bytes);
    assert_eq!(got_sha, exp_sha, "hash drift: {{rel}}");
}}

fn check_v1_guard(root: &Path, live: &str, snap: &str, exp: &str) {{
    let live_bytes = read_bytes(&root.join(live));
    let orig_dir = root.join(FRG_ORIG_DIR);
    let snap_bytes = read_bytes(&orig_dir.join(snap));
    let live_sha = sha256_hex(&live_bytes);
    let snap_sha = sha256_hex(&snap_bytes);
    assert_eq!(live_sha, exp, "VR2-A drift: {{live}}");
    assert_eq!(snap_sha, exp, "v1 snap drift: {{snap}}");
    assert_eq!(live_bytes, snap_bytes, "guard diff: {{live}}");
}}

#[test]
fn epoch_v2_selected_baseline_files_and_non_conflation_are_exact() {{
    let root = workspace_root();
    let pins_dir = root.join(SOURCE_PINS_DIR);
    let dec_path = pins_dir.join("OWNER_DECISION_DUAL_EPOCH_V2.json");
    let decision = read_pinned_json(&dec_path, DECISION_SHA);
    assert_eq!(json_str(&decision, "decision_id"), DECISION_ID);
    assert!(json_bool(&decision, "vr2a_no_repin_preserved"));
    let d_stat = json_str(&decision, "legacy_v1_reporting_status");
    assert_eq!(d_stat, V1_STATUS);

    let base_path = pins_dir.join("SELECTED_EPOCH_V2_BASELINE.json");
    let base = read_pinned_json(&base_path, BASELINE_SHA);
    let schema = json_str(&base, "schema");
    assert_eq!(schema, "vigilode.source-baseline.epoch-v2.v1");
    assert_eq!(json_str(&base, "decision_id"), DECISION_ID);
    let commit = json_str(&base, "code_baseline_commit");
    assert_eq!(commit, BASELINE_COMMIT);
    let tree = json_str(&base, "code_baseline_tree");
    assert_eq!(tree, BASELINE_TREE);
    assert!(json_bool(&base, "vr2a_no_repin_preserved"));
    let b_stat = json_str(&base, "legacy_v1_reporting_status");
    assert_eq!(b_stat, V1_STATUS);
    let m_sha = json_str(&base, "lib_rs_symbol_export_manifest_sha256");
    assert_eq!(m_sha, MANIFEST_SHA);

    let nc = &base["non_conflation_clause"];
    let false_flags = [
        "semantic_equivalence_claimed",
        "cost_memory_api_equivalence_claimed",
        "mol_gate_resolved_by_epoch_v2",
        "coverage_gate_resolved_by_epoch_v2",
        "g0_achieved_by_epoch_v2",
        "production_default_changed",
    ];
    for flag in false_flags {{
        assert!(!json_bool(nc, flag), "non-conflation {{flag}}");
    }}

    let core = json_arr(&base, "core_16_legacy_lineage_files");
    let adj_key = "adjacent_crate_files_changed_since_472004029";
    let adjacent = json_arr(&base, adj_key);
    assert_eq!(core.len(), CORE_16_COUNT, "core 16 count");
    assert_eq!(adjacent.len(), ADJACENT_COUNT, "adjacent count");

    let mut seen = BTreeSet::new();
    for entry in core {{
        verify_entry(&root, entry, &mut seen);
    }}
    for entry in adjacent {{
        verify_entry(&root, entry, &mut seen);
    }}
    assert_eq!(seen.len(), CORE_16_COUNT + ADJACENT_COUNT);
}}

#[test]
fn legacy_v1_g3_and_h2_guards_remain_byte_identical_to_v1_snapshots() {{
    let root = workspace_root();
    let g3 = "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs";
    let h2 = "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs";
    check_v1_guard(&root, g3, "ppsw1_6b_contracts.rs", LEGACY_G3_SHA);
    check_v1_guard(&root, h2, "ptsw2b_contracts.rs", LEGACY_H2_SHA);
}}

#[test]
fn lib_rs_matches_sha256_and_ast_symbol_export_manifest() {{
    let root = workspace_root();
    let lib_path = root.join("crates/rodas5p-integrators/src/lib.rs");
    let lib_bytes = read_bytes(&lib_path);
    let lib_sha = sha256_hex(&lib_bytes);
    assert_eq!(lib_sha, LIB_RS_SHA, "lib.rs SHA-256 drift");

    let pins_dir = root.join(SOURCE_PINS_DIR);
    let m_path = pins_dir.join("LIB_RS_SYMBOL_EXPORT_MANIFEST.json");
    let manifest = read_pinned_json(&m_path, MANIFEST_SHA);
    let m_schema = json_str(&manifest, "schema");
    assert_eq!(m_schema, "vigilode.lib-rs.symbol-export-manifest.v1");
    let raw_sha = json_str(&manifest, "lib_rs_raw_sha256");
    assert_eq!(raw_sha, LIB_RS_SHA);
    let tup_sha = json_str(&manifest, "canonical_tuples_sha256");
    assert_eq!(tup_sha, TUPLES_SHA);

    let entries = json_arr(&manifest, "entries");
    let mut mod_count = 0usize;
    let mut pub_mod_count = 0usize;
    let mut priv_mod_count = 0usize;
    let mut pub_use_count = 0usize;
    let mut tuple_set: BTreeSet<(&str, &str, &str, &str)> = BTreeSet::new();
    let mut hasher = Sha256::new();
    let mut prev_tuple: Option<(&str, &str, &str, &str)> = None;

    for row in entries {{
        let cols = row.as_array().expect("row must be array");
        assert_eq!(cols.len(), 4, "tuple must have 4 fields");
        let kind = cols[0].as_str().expect("kind str");
        let vis = cols[1].as_str().expect("vis str");
        let path = cols[2].as_str().expect("path str");
        let cfg = cols[3].as_str().expect("cfg str");

        let tuple = (kind, vis, path, cfg);
        if let Some(prev) = prev_tuple {{
            assert!(prev <= tuple, "entries must be sorted");
        }}
        prev_tuple = Some(tuple);

        hasher.update(kind.as_bytes());
        hasher.update(b"\\t");
        hasher.update(vis.as_bytes());
        hasher.update(b"\\t");
        hasher.update(path.as_bytes());
        hasher.update(b"\\t");
        hasher.update(cfg.as_bytes());
        hasher.update(b"\\n");

        if kind == "mod" {{
            mod_count += 1;
            if vis == "pub" {{
                pub_mod_count += 1;
            }} else if vis == "private" {{
                priv_mod_count += 1;
            }}
        }} else if kind == "use" && vis == "pub" {{
            pub_use_count += 1;
        }}
        tuple_set.insert(tuple);
    }}

    assert_eq!(mod_count, MOD_COUNT, "mod count drift");
    assert_eq!(pub_mod_count, PUB_MOD_COUNT, "pub mod drift");
    assert_eq!(priv_mod_count, PRIV_MOD_COUNT, "priv mod drift");
    assert_eq!(pub_use_count, PUB_USE_COUNT, "pub use drift");

    let got_tup = bytes_to_hex(hasher.finalize().as_slice());
    assert_eq!(got_tup, TUPLES_SHA, "tuples hash drift");

    let required_unconditional = [
        ("mod", "pub", "mol"),
        ("mod", "pub", "stage_clients"),
        ("mod", "pub", "imex_rosenbrock"),
        ("mod", "pub", "frg_guard"),
        ("use", "pub", "problem::OdeProblem"),
        ("use", "pub", "rodas5p_fast::integrate_rodas5p_fast_observed"),
        ("use", "pub", "rodas5p_matrix_free_fast::Rodas5pMfFastWorkspace"),
        ("use", "pub", "rodas5p_matrix_free_fast::integrate_rodas5p_mf_fast_observed"),
        ("use", "pub", "sequential::sequential_matrix_free_step"),
        ("use", "pub", "routing::integrate_rodas5p_routed_observed"),
    ];
    for (kind, vis, path) in required_unconditional {{
        let key = (kind, vis, path, "unconditional");
        assert!(tuple_set.contains(&key), "missing: {{path}}");
    }}

    let rg_cfg = "cfg(feature = \\"research-gates\\")";
    let required_research_gates = [
        ("mod", "pub", "n01_frozen_source_bundle"),
        ("mod", "pub", "n01_mass_action_client"),
    ];
    for (kind, vis, path) in required_research_gates {{
        let key = (kind, vis, path, rg_cfg);
        assert!(tuple_set.contains(&key), "missing gated: {{path}}");
    }}
}}
"""
    for lineno, line in enumerate(text.splitlines(), 1):
        if len(line) > 100:
            raise ValueError(
                f"Generated Rust line {lineno} exceeds 100 chars ({len(line)}): {line}"
            )
        if line != line.rstrip():
            raise ValueError(f"Generated Rust line {lineno} has trailing whitespace")
    return text


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Generate Commit 2 Dual-Epoch v2 cutover artifacts after G-E2-1..G-E2-5 pass."
    )
    ap.add_argument("--worktree", required=True, help="Path to git worktree")
    ap.add_argument(
        "--gates-result",
        required=True,
        help="Path to GATES_E2_VERIFICATION_RESULT.json produced by verify_epoch_v2_gates.py",
    )
    ap.add_argument(
        "--code-commit",
        required=True,
        help="Commit 1 SHA (must match gates-result code_commit exactly)",
    )
    args = ap.parse_args(argv)

    worktree = Path(args.worktree).resolve()
    gates_path = Path(args.gates_result).resolve()

    if not worktree.is_dir():
        print(f"REFUSED: worktree not found: {worktree}", file=sys.stderr)
        return 1
    if not gates_path.is_file():
        print(f"REFUSED: gates-result not found: {gates_path}", file=sys.stderr)
        return 1

    try:
        resolved_commit = (
            git_output(worktree, "rev-parse", "--verify", f"{args.code_commit}^{{commit}}")
            .decode("utf-8")
            .strip()
        )
        resolved_tree = (
            git_output(worktree, "rev-parse", "--verify", f"{resolved_commit}^{{tree}}")
            .decode("utf-8")
            .strip()
        )
        head_commit = git_output(worktree, "rev-parse", "HEAD").decode("utf-8").strip()
    except subprocess.CalledProcessError as exc:
        print(
            f"REFUSED: git rev-parse failed for --code-commit {args.code_commit}: {exc}",
            file=sys.stderr,
        )
        return 1

    gates_raw = gates_path.read_bytes()
    gates_sha = sha256_bytes(gates_raw)
    try:
        gates_doc = json.loads(gates_raw.decode("utf-8"))
    except Exception as exc:
        print(f"REFUSED: invalid JSON in --gates-result: {exc}", file=sys.stderr)
        return 1

    # Strict pre-cutover gate refusal checks.
    if gates_doc.get("all_five_gates_passed") is not True:
        print(
            "REFUSED: gates-result does not have all_five_gates_passed == True "
            f"(got {gates_doc.get('all_five_gates_passed')!r}, statuses={gates_doc.get('gate_statuses')})",
            file=sys.stderr,
        )
        return 1

    gates_map = gates_doc.get("gates")
    if not isinstance(gates_map, dict):
        print("REFUSED: gates-result missing gates dictionary", file=sys.stderr)
        return 1
    for gid in ("G-E2-1", "G-E2-2", "G-E2-3", "G-E2-4", "G-E2-5"):
        if not isinstance(gates_map.get(gid), dict) or gates_map[gid].get("status") != "PASS":
            print(f"REFUSED: gate {gid} is not PASS in gates-result", file=sys.stderr)
            return 1

    if gates_doc.get("failure_count", 1) != 0:
        print(
            f"REFUSED: gates-result has non-zero failure_count={gates_doc.get('failure_count')}",
            file=sys.stderr,
        )
        return 1

    if gates_doc.get("decision_id") != EXPECTED_DECISION_ID:
        print(
            f"REFUSED: gates-result decision_id={gates_doc.get('decision_id')!r} != {EXPECTED_DECISION_ID!r}",
            file=sys.stderr,
        )
        return 1

    if gates_doc.get("code_commit") != resolved_commit:
        print(
            f"REFUSED: code_commit mismatch: gates-result has {gates_doc.get('code_commit')!r}, "
            f"--code-commit resolved to {resolved_commit!r}",
            file=sys.stderr,
        )
        return 1

    if gates_doc.get("code_tree") != resolved_tree:
        print(
            f"REFUSED: code_tree mismatch: gates-result has {gates_doc.get('code_tree')!r}, "
            f"resolved tree is {resolved_tree!r}",
            file=sys.stderr,
        )
        return 1

    if head_commit != resolved_commit:
        print(
            f"REFUSED: worktree HEAD ({head_commit}) must equal Commit 1 --code-commit ({resolved_commit}) "
            "before generating Commit 2 cutover artifacts",
            file=sys.stderr,
        )
        return 1

    # Validate OWNER_DECISION_DUAL_EPOCH_V2.json matches Gate 1 pin.
    owner_path = worktree / OWNER_DECISION_REL
    if not owner_path.is_file():
        print(f"REFUSED: missing {OWNER_DECISION_REL}", file=sys.stderr)
        return 1
    owner_raw = owner_path.read_bytes()
    owner_sha = sha256_bytes(owner_raw)
    if owner_sha != gates_map["G-E2-1"].get("owner_decision_sha256"):
        print(
            f"REFUSED: {OWNER_DECISION_REL} SHA-256 ({owner_sha}) differs from Gate 1 pin "
            f"({gates_map['G-E2-1'].get('owner_decision_sha256')})",
            file=sys.stderr,
        )
        return 1
    owner_doc = json.loads(owner_raw.decode("utf-8"))

    # Re-verify core 16 lineage files and adjacent crates/** delta on disk against Commit 1.
    g2 = gates_map["G-E2-2"]
    core_16_src = g2.get("core_16_legacy_lineage_files", [])
    adj_src = g2.get("adjacent_crate_files_changed_since_472004029", [])
    if len(core_16_src) != 16:
        print(
            f"REFUSED: expected 16 core lineage files in Gate 2, got {len(core_16_src)}",
            file=sys.stderr,
        )
        return 1

    core_16_clean: list[dict[str, Any]] = []
    for item in core_16_src:
        rel = item["path"]
        p = worktree / rel
        if not p.is_file() or sha256_file(p) != item["sha256"]:
            print(
                f"REFUSED: worktree file drift since Commit 1 on core lineage file: {rel}",
                file=sys.stderr,
            )
            return 1
        core_16_clean.append(
            {
                "path": rel,
                "git_blob_sha1": item["git_blob_sha1"],
                "sha256": item["sha256"],
                "bytes": item["bytes"],
                "v1_ancestor_verified": bool(item.get("v1_ancestor_verified", True)),
                "changed_from_v1": bool(item.get("changed_from_v1", False)),
                "changed_from_472004029": bool(item.get("changed_from_472004029", False)),
            }
        )

    adj_clean: list[dict[str, Any]] = []
    for item in sorted(adj_src, key=lambda r: r["path"]):
        rel = item["path"]
        p = worktree / rel
        deleted = bool(item.get("deleted", False))
        if deleted:
            if p.exists():
                print(f"REFUSED: deleted crate file exists on disk: {rel}", file=sys.stderr)
                return 1
            adj_clean.append(
                {
                    "path": rel,
                    "git_status": item["git_status"],
                    "deleted": True,
                    "git_blob_sha1": None,
                    "sha256": None,
                    "bytes": 0,
                }
            )
        else:
            if not p.is_file() or sha256_file(p) != item["sha256"]:
                print(
                    f"REFUSED: worktree file drift since Commit 1 on crate file: {rel}",
                    file=sys.stderr,
                )
                return 1
            adj_clean.append(
                {
                    "path": rel,
                    "git_status": item["git_status"],
                    "deleted": False,
                    "git_blob_sha1": item["git_blob_sha1"],
                    "sha256": item["sha256"],
                    "bytes": item["bytes"],
                }
            )

    # 1. Generate LIB_RS_SYMBOL_EXPORT_MANIFEST.json from Commit 1 lib.rs (verified == disk).
    commit_lib_bytes = git_output(worktree, "show", f"{resolved_commit}:{LIB_RS_REL}")
    disk_lib_path = worktree / LIB_RS_REL
    if disk_lib_path.read_bytes() != commit_lib_bytes:
        print("REFUSED: worktree lib.rs differs from Commit 1 lib.rs", file=sys.stderr)
        return 1
    st_res = lib_ast.run_self_tests(disk_lib_path)
    if not st_res["self_test_passed"]:
        print("REFUSED: lib.rs AST extractor self-test failed", file=sys.stderr)
        return 1

    lib_surface = lib_ast.extract_surface_from_source(
        commit_lib_bytes.decode("utf-8"), LIB_RS_REL
    )
    lib_manifest_text = json.dumps(lib_surface, indent=2) + "\n"
    lib_manifest_sha = sha256_bytes(lib_manifest_text.encode("utf-8"))

    # 2. Build SELECTED_EPOCH_V2_BASELINE.json.
    try:
        gates_ref = gates_path.relative_to(worktree).as_posix()
    except ValueError:
        gates_ref = str(gates_path)

    selected_baseline = {
        "schema": "vigilode.source-baseline.epoch-v2.v1",
        "epoch_id": "epoch-v2",
        "decision_id": EXPECTED_DECISION_ID,
        "generated_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "supersedes_epoch": SUPERSEDES_EPOCH,
        "legacy_v1_selected_source_commit": LEGACY_472004029_COMMIT,
        "code_baseline_commit": resolved_commit,
        "code_baseline_tree": resolved_tree,
        "two_commit_separation": True,
        "vr2a_no_repin_preserved": True,
        "legacy_v1_reporting_status": EXPECTED_REPORTING_STATUS,
        "owner_decision_ref": OWNER_DECISION_REL,
        "owner_decision_sha256": owner_sha,
        "gates_verification_result_ref": gates_ref,
        "gates_verification_result_sha256": gates_sha,
        "lib_rs_symbol_export_manifest_ref": LIB_MANIFEST_REL,
        "lib_rs_symbol_export_manifest_sha256": lib_manifest_sha,
        "lib_rs_ast_summary": {
            "lib_rs_raw_sha256": lib_surface["lib_rs_raw_sha256"],
            "canonical_tuples_sha256": lib_surface["canonical_tuples_sha256"],
            "counts": lib_surface["counts"],
        },
        "non_conflation_clause": owner_doc["non_conflation_clause"],
        "explicit_non_equivalence_acknowledgments": owner_doc[
            "non_equivalence_acknowledgments"
        ],
        "legacy_v1_guard_snapshots": g2.get("legacy_guard_snapshots", []),
        "core_16_legacy_lineage_files": core_16_clean,
        "adjacent_crate_files_changed_since_472004029_count": len(adj_clean),
        "adjacent_crate_files_changed_since_472004029": adj_clean,
    }
    selected_baseline_text = json.dumps(selected_baseline, indent=2) + "\n"
    selected_baseline_sha = sha256_bytes(selected_baseline_text.encode("utf-8"))

    # 3. Render crates/rodas5p-integrators/tests/epoch_v2_source_baseline_contracts.rs.
    counts = lib_surface["counts"]
    rust_test_text = render_rust_contract_test(
        code_baseline_commit=resolved_commit,
        code_baseline_tree=resolved_tree,
        selected_baseline_sha256=selected_baseline_sha,
        lib_manifest_sha256=lib_manifest_sha,
        owner_decision_sha256=owner_sha,
        lib_rs_raw_sha256=lib_surface["lib_rs_raw_sha256"],
        canonical_tuples_sha256=lib_surface["canonical_tuples_sha256"],
        core_16_count=len(core_16_clean),
        adjacent_count=len(adj_clean),
        mod_count=counts["total_mod_declarations"],
        pub_mod_count=counts["total_pub_mod_declarations"],
        priv_mod_count=counts["total_private_mod_declarations"],
        pub_use_count=counts["total_pub_use_symbols"],
    )

    # Atomically write all 3 Commit 2 artifacts now that every validation succeeded.
    lib_manifest_path = worktree / LIB_MANIFEST_REL
    selected_baseline_path = worktree / SELECTED_BASELINE_REL
    cutover_test_path = worktree / CUTOVER_TEST_REL

    lib_manifest_path.parent.mkdir(parents=True, exist_ok=True)
    lib_manifest_path.write_text(lib_manifest_text, encoding="utf-8")
    selected_baseline_path.write_text(selected_baseline_text, encoding="utf-8")
    cutover_test_path.write_text(rust_test_text, encoding="utf-8")

    summary = {
        "generated": True,
        "decision_id": EXPECTED_DECISION_ID,
        "code_baseline_commit": resolved_commit,
        "code_baseline_tree": resolved_tree,
        "artifacts": {
            LIB_MANIFEST_REL: {
                "sha256": lib_manifest_sha,
                "bytes": len(lib_manifest_text.encode("utf-8")),
            },
            SELECTED_BASELINE_REL: {
                "sha256": selected_baseline_sha,
                "bytes": len(selected_baseline_text.encode("utf-8")),
                "core_16_count": len(core_16_clean),
                "adjacent_crate_files_count": len(adj_clean),
            },
            CUTOVER_TEST_REL: {
                "sha256": sha256_bytes(rust_test_text.encode("utf-8")),
                "bytes": len(rust_test_text.encode("utf-8")),
            },
        },
    }
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
