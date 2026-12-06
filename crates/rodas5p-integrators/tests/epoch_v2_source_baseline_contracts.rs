//! Dual-Epoch v2 active source-identity and `src/lib.rs` AST symbol-export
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

const BASELINE_REL: &str = "research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json";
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
    assert_eq!(baseline["mol_r1_closed_by_epoch_v2"].as_bool(), Some(false));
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
fn epoch_v2_lib_rs_ast_symbol_export_manifest_matches_independently() {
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
    assert_ne!(
        sha256_hex(rewrapped.as_bytes()),
        sha256_hex(source.as_bytes())
    );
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
