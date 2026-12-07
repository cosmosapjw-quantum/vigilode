//! Epoch v2 source-identity guard (Owner Decision `OD-REL-EPOCH-V2-20261206`).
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
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

const DECISION_ID: &str = "OD-REL-EPOCH-V2-20261206";
const V1_STATUS: &str = "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD-REL-EPOCH-V2-20261206";
const BASELINE_COMMIT: &str = "14076722cf34d64c6cac9eed73f57d85969fa6b4";
const BASELINE_TREE: &str = "5fced5d52e30324c943f11853e706ec14bc50505";
const BASELINE_SHA: &str = "c7fd8f9b2e430aca0493ef91f81b0128315780c1d0114520bde9cb67134f0efa";
const MANIFEST_SHA: &str = "311e9c2c9a5ffceb457d7c3e62eff7e36313cf6368fd8947cb5b72af44064c25";
const DECISION_SHA: &str = "6069dbc41a2c0dade96bb95350a5d94995eb9d7d8c9a19024d16db22e225f6dc";
const LIB_RS_SHA: &str = "cf722a1d8b3b8c70e50e84063c4d8590d2e194c15d7580476fc54e8a68e2c34f";
const TUPLES_SHA: &str = "08d63a7aeb0db1f81786e5c7024de642ec708072a881dff363b9e1d964c94ee0";
const LEGACY_G3_SHA: &str = "d4205e029680c4cb8a9b68a2b3339f36299463e750363a0d7183b4af8a7f1c46";
const LEGACY_H2_SHA: &str = "a1d6dc6d8e604dfab0444c85bea557a74232548a51b46ac9dd0211a6a8f0188e";

const SOURCE_PINS_DIR: &str = "research/vigilode_release/20261206_next/source_pins";
const FRG_ORIG_DIR: &str = "research/vigilode_release/20261206_frg/source_pins/original_tests";

const CORE_16_COUNT: usize = 16;
const ADJACENT_COUNT: usize = 103;
const MOD_COUNT: usize = 135;
const PUB_MOD_COUNT: usize = 64;
const PRIV_MOD_COUNT: usize = 71;
const PUB_USE_COUNT: usize = 1065;

fn workspace_root() -> PathBuf {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = crate_dir.parent().expect("crate parent");
    let root = crates_dir.parent().expect("workspace root");
    root.to_path_buf()
}

fn bytes_to_hex(digest: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(digest.len() * 2);
    for &byte in digest {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    out
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    bytes_to_hex(digest.as_slice())
}

fn read_bytes(path: &Path) -> Vec<u8> {
    let display = path.display();
    let res = fs::read(path);
    res.unwrap_or_else(|e| panic!("read {display}: {e}"))
}

fn read_pinned_json(path: &Path, expected: &str) -> Value {
    let bytes = read_bytes(path);
    let got = sha256_hex(&bytes);
    let display = path.display();
    assert_eq!(got, expected, "JSON hash drift: {display}");
    let parsed: Result<Value, _> = serde_json::from_slice(&bytes);
    parsed.unwrap_or_else(|e| panic!("JSON {display}: {e}"))
}

fn json_str<'a>(obj: &'a Value, key: &str) -> &'a str {
    let val = obj[key].as_str();
    val.unwrap_or_else(|| panic!("missing str {key}"))
}

fn json_bool(obj: &Value, key: &str) -> bool {
    let val = obj[key].as_bool();
    val.unwrap_or_else(|| panic!("missing bool {key}"))
}

fn json_u64(obj: &Value, key: &str) -> u64 {
    let val = obj[key].as_u64();
    val.unwrap_or_else(|| panic!("missing u64 {key}"))
}

fn json_arr<'a>(obj: &'a Value, key: &str) -> &'a [Value] {
    let val = obj[key].as_array();
    val.unwrap_or_else(|| panic!("missing array {key}"))
}

fn verify_entry(root: &Path, row: &Value, seen: &mut BTreeSet<String>) {
    let rel = json_str(row, "path");
    assert!(seen.insert(rel.to_owned()), "dup: {rel}");
    let full = root.join(rel);
    let deleted = row["deleted"].as_bool().unwrap_or(false);
    if deleted {
        assert!(!full.exists(), "deleted exists: {rel}");
        return;
    }
    let exp_sha = json_str(row, "sha256");
    let exp_len = json_u64(row, "bytes");
    let bytes = read_bytes(&full);
    let got_len = u64::try_from(bytes.len()).expect("len u64");
    assert_eq!(got_len, exp_len, "size drift: {rel}");
    let got_sha = sha256_hex(&bytes);
    assert_eq!(got_sha, exp_sha, "hash drift: {rel}");
}

fn check_v1_guard(root: &Path, live: &str, snap: &str, exp: &str) {
    let live_bytes = read_bytes(&root.join(live));
    let orig_dir = root.join(FRG_ORIG_DIR);
    let snap_bytes = read_bytes(&orig_dir.join(snap));
    let live_sha = sha256_hex(&live_bytes);
    let snap_sha = sha256_hex(&snap_bytes);
    assert_eq!(live_sha, exp, "VR2-A drift: {live}");
    assert_eq!(snap_sha, exp, "v1 snap drift: {snap}");
    assert_eq!(live_bytes, snap_bytes, "guard diff: {live}");
}

#[test]
fn epoch_v2_selected_baseline_files_and_non_conflation_are_exact() {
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
    for flag in false_flags {
        assert!(!json_bool(nc, flag), "non-conflation {flag}");
    }

    let core = json_arr(&base, "core_16_legacy_lineage_files");
    let adj_key = "adjacent_crate_files_changed_since_472004029";
    let adjacent = json_arr(&base, adj_key);
    assert_eq!(core.len(), CORE_16_COUNT, "core 16 count");
    assert_eq!(adjacent.len(), ADJACENT_COUNT, "adjacent count");

    let mut seen = BTreeSet::new();
    for entry in core {
        verify_entry(&root, entry, &mut seen);
    }
    for entry in adjacent {
        verify_entry(&root, entry, &mut seen);
    }
    assert_eq!(seen.len(), CORE_16_COUNT + ADJACENT_COUNT);
}

#[test]
fn legacy_v1_g3_and_h2_guards_remain_byte_identical_to_v1_snapshots() {
    let root = workspace_root();
    let g3 = "crates/rodas5p-integrators/tests/ppsw1_6b_contracts.rs";
    let h2 = "crates/rodas5p-integrators/tests/ptsw2b_contracts.rs";
    check_v1_guard(&root, g3, "ppsw1_6b_contracts.rs", LEGACY_G3_SHA);
    check_v1_guard(&root, h2, "ptsw2b_contracts.rs", LEGACY_H2_SHA);
}

#[test]
fn lib_rs_matches_sha256_and_ast_symbol_export_manifest() {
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

    for row in entries {
        let cols = row.as_array().expect("row must be array");
        assert_eq!(cols.len(), 4, "tuple must have 4 fields");
        let kind = cols[0].as_str().expect("kind str");
        let vis = cols[1].as_str().expect("vis str");
        let path = cols[2].as_str().expect("path str");
        let cfg = cols[3].as_str().expect("cfg str");

        let tuple = (kind, vis, path, cfg);
        if let Some(prev) = prev_tuple {
            assert!(prev <= tuple, "entries must be sorted");
        }
        prev_tuple = Some(tuple);

        hasher.update(kind.as_bytes());
        hasher.update(b"\t");
        hasher.update(vis.as_bytes());
        hasher.update(b"\t");
        hasher.update(path.as_bytes());
        hasher.update(b"\t");
        hasher.update(cfg.as_bytes());
        hasher.update(b"\n");

        if kind == "mod" {
            mod_count += 1;
            if vis == "pub" {
                pub_mod_count += 1;
            } else if vis == "private" {
                priv_mod_count += 1;
            }
        } else if kind == "use" && vis == "pub" {
            pub_use_count += 1;
        }
        tuple_set.insert(tuple);
    }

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
        (
            "use",
            "pub",
            "rodas5p_fast::integrate_rodas5p_fast_observed",
        ),
        (
            "use",
            "pub",
            "rodas5p_matrix_free_fast::Rodas5pMfFastWorkspace",
        ),
        (
            "use",
            "pub",
            "rodas5p_matrix_free_fast::integrate_rodas5p_mf_fast_observed",
        ),
        ("use", "pub", "sequential::sequential_matrix_free_step"),
        ("use", "pub", "routing::integrate_rodas5p_routed_observed"),
    ];
    for (kind, vis, path) in required_unconditional {
        let key = (kind, vis, path, "unconditional");
        assert!(tuple_set.contains(&key), "missing: {path}");
    }

    let rg_cfg = "cfg(feature = \"research-gates\")";
    let required_research_gates = [
        ("mod", "pub", "n01_frozen_source_bundle"),
        ("mod", "pub", "n01_mass_action_client"),
    ];
    for (kind, vis, path) in required_research_gates {
        let key = (kind, vis, path, rg_cfg);
        assert!(tuple_set.contains(&key), "missing gated: {path}");
    }
}
