#!/usr/bin/env python3
"""Q30 Coverage Plan & Resumable Sharded Regression Builder (VIGILODE-RC-PRODUCTION-DAG).

Statically audits VigilODE's CI workflows, change-based test selector, ignored-test
reachability checker, full-release-gate historical failures, and all #[test] / #[ignore]
functions across:
  - 5 production normal crates (production.yml)
  - 7 ignored-tests CI crates (ignored-tests.yml)

Strictly enforces OQ-6 isolation:
  - Asserts 0 *holdout* / *confirmatory* files exist on disk in WT.
  - Never opens, reads, checks out, or creates any protected file.
  - Inspects protected git-tree paths strictly via `git ls-tree --name-only` metadata.
  - Flags every on-disk test function whose source mentions `holdout` or `confirmatory`
    as `OQ6_DEFERRED_UNTIL_OWNER_OPENING` and segregates it into `post_oq6_only`.

Proves zero regex-prefix / substring collisions under mandatory `--exact` sharding,
verifies the 2 CI negative-control gates from read-only pre-captured logs, runs
non-destructive `select_tests.py` full-mode unit checks (without invoking `cargo`),
and emits:
  - $OUT/shard_plan.jsonl.gz (deterministic gzip mtime=0)
  - $OUT/coverage_plan.json
  - $OUT/raw_manifest.json
  - $OUT/validation.json
  - $OUT/review.json
  - $RUN/selector_full_mode_audit.json (external run receipt)
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tomllib
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

PRODUCTION_NORMAL_5 = (
    "rodas5p-core",
    "rodas5p-krylov",
    "rodas5p-integrators",
    "vigilode",
    "vigilode-coupled",
)
IGNORED_CI_7 = (
    "rodas5p-core",
    "rodas5p-krylov",
    "rodas5p-integrators",
    "rodas5p-fair-ab",
    "rodas5p-cli",
    "vigilode",
    "vigilode-coupled",
)
RESEARCH_CLI_2 = ("rodas5p-fair-ab", "rodas5p-cli")

NEG_CONTROL_SPECS = (
    {
        "id": "NC-01",
        "package": "rodas5p-integrators",
        "target": "dense_wfiltered_contracts",
        "full_test_name": "prothero_robinson_wfiltered_enforce_kill_gate",
        "expected_exit_code": 101,
        "expected_signature": "KILL GATE: 2.143x the Off accepted-step count > 1.3x",
        "log_filename": "q30_neg_kill_gate.log",
        "exit_key": "neg_kill_gate_exit",
        "workflow_step": "The recorded kill gate still fails",
    },
    {
        "id": "NC-02",
        "package": "rodas5p-integrators",
        "target": "stage_clients_krylov_contracts",
        "full_test_name": "merged_hook_solution_meets_the_protected_threshold",
        "expected_exit_code": 101,
        "expected_signature": "the merged hook accepted a stage solution with residual",
        "log_filename": "q30_neg_merged_hook.log",
        "exit_key": "neg_merged_hook_exit",
        "workflow_step": "The recorded stopping-test difference of the merged hook still fails",
    },
)

FIXED_SINGLE_THREAD_ENV = {
    "CARGO_BUILD_JOBS": "2",
    "CARGO_NET_OFFLINE": "true",
    "MKL_NUM_THREADS": "1",
    "OMP_NUM_THREADS": "1",
    "OPENBLAS_NUM_THREADS": "1",
    "RAYON_NUM_THREADS": "1",
    "RUST_TEST_THREADS": "1",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> dict[str, Any]:
    raw = path.read_bytes()
    return {
        "bytes": len(raw),
        "lines": raw.count(b"\n") + (1 if raw and not raw.endswith(b"\n") else 0),
        "sha256": sha256_bytes(raw),
    }


def canonical_json(obj: Any) -> str:
    return json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n"


def compact_json(obj: Any) -> str:
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def write_deterministic_jsonl_gz(path: Path, rows: list[dict[str, Any]]) -> dict[str, Any]:
    buf = io.BytesIO()
    raw_lines = "".join(compact_json(r) + "\n" for r in rows).encode("utf-8")
    with gzip.GzipFile(filename="", mode="wb", fileobj=buf, compresslevel=9, mtime=0) as gz:
        gz.write(raw_lines)
    gz_bytes = buf.getvalue()
    path.write_bytes(gz_bytes)
    return {
        "rows": len(rows),
        "uncompressed_bytes": len(raw_lines),
        "uncompressed_sha256": sha256_bytes(raw_lines),
        "gzip_bytes": len(gz_bytes),
        "gzip_sha256": sha256_bytes(gz_bytes),
    }


def git_out(wt: Path, *args: str) -> str:
    return subprocess.check_output(["git", "-C", str(wt), *args], text=True).strip()


# ---------------------------------------------------------------------------
# OQ-6 Protection Verification (metadata-only; zero opening of protected paths)
# ---------------------------------------------------------------------------


def verify_oq6_isolation(wt: Path) -> dict[str, Any]:
    all_tree = git_out(wt, "ls-tree", "-r", "--name-only", "HEAD").splitlines()
    prot_git = sorted(p for p in all_tree if ("holdout" in p.lower() or "confirmatory" in p.lower()))
    prot_on_disk = sorted(
        str(p.relative_to(wt))
        for p in wt.rglob("*")
        if ("holdout" in p.name.lower() or "confirmatory" in p.name.lower())
    )
    assert len(prot_on_disk) == 0, f"OQ-6 VIOLATION: protected files on disk: {prot_on_disk}"

    prot_crates = [p for p in prot_git if p.startswith("crates/")]
    prot_crate_tests = []
    prot_crate_examples = []
    for rel in prot_crates:
        assert not (wt / rel).exists(), f"OQ-6 VIOLATION: protected crate file exists on disk: {rel}"
        parts = Path(rel).parts
        # crates/<pkg_dir>/tests/<stem>.rs or crates/<pkg_dir>/examples/<stem>.rs
        pkg_dir = parts[1]
        sub = parts[2] if len(parts) > 2 else ""
        if sub == "tests" and rel.endswith(".rs"):
            prot_crate_tests.append(
                {
                    "package": pkg_dir,
                    "target": Path(rel).stem,
                    "target_kind": "test",
                    "git_tree_path_metadata_only": rel,
                    "exists_on_disk": False,
                    "opened": False,
                    "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING",
                    "in_production_normal_5": pkg_dir in PRODUCTION_NORMAL_5,
                    "in_ignored_ci_7": pkg_dir in IGNORED_CI_7,
                }
            )
        elif sub == "examples" and rel.endswith(".rs"):
            prot_crate_examples.append(
                {
                    "package": pkg_dir,
                    "example": Path(rel).stem,
                    "git_tree_path_metadata_only": rel,
                    "exists_on_disk": False,
                    "opened": False,
                    "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING",
                }
            )
    return {
        "locked": True,
        "policy": "Zero opening, checkout, generation, or execution of holdout/confirmatory files or tests prior to explicit owner OQ6 --trust.",
        "protected_files_opened": 0,
        "protected_paths_on_disk_count": 0,
        "protected_paths_in_git_tree_total": len(prot_git),
        "protected_paths_under_crates_git_tree": len(prot_crates),
        "protected_crate_test_targets_metadata_only": prot_crate_tests,
        "protected_crate_examples_metadata_only": prot_crate_examples,
    }


# ---------------------------------------------------------------------------
# Static Rust Tokenizer & Module-Tree Test Parser
# ---------------------------------------------------------------------------


def tokenize_rust(text: str) -> list[tuple[str, str, int, int, int]]:
    """Tokenize Rust source into (kind, value, line_1based, start_byte, end_byte).

    Drops regular comments and whitespace; preserves string/char literals as 'lit'
    so attributes inside comments or strings can never cause false positives.
    """
    toks: list[tuple[str, str, int, int, int]] = []
    i, n, line = 0, len(text), 1
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if c.isspace():
            i += 1
            continue
        if text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
            continue
        if text.startswith("/*", i):
            depth, k = 1, i + 2
            while k < n and depth:
                if text.startswith("/*", k):
                    depth += 1
                    k += 2
                elif text.startswith("*/", k):
                    depth -= 1
                    k += 2
                else:
                    if text[k] == "\n":
                        line += 1
                    k += 1
            i = k
            continue
        word_start = i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")
        raw = re.match(r'(?:b|c)?r(#*)"', text[i : i + 64]) if c in "bcr" and word_start else None
        if raw:
            hashes = raw.group(1)
            end = text.find('"' + hashes, i + raw.end())
            end = n - 1 if end < 0 else end + len(hashes)
            lit = text[i : end + 1]
            toks.append(("lit", lit, line, i, end + 1))
            line += lit.count("\n")
            i = end + 1
            continue
        if c == '"' or (c in "bc" and word_start and text.startswith('"', i + 1)):
            k = i + (1 if c == '"' else 2)
            while k < n and text[k] != '"':
                k += 2 if text[k] == "\\" else 1
            lit = text[i : k + 1]
            toks.append(("lit", lit, line, i, k + 1))
            line += lit.count("\n")
            i = k + 1
            continue
        if c == "'":
            m = re.match(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]{1,6}\}|.)|[^\\'\n])'", text[i : i + 16])
            if m:
                toks.append(("lit", m.group(0), line, i, i + m.end()))
                i += m.end()
                continue
            m = re.match(r"'[A-Za-z_][A-Za-z0-9_]*", text[i : i + 200])
            if m:
                toks.append(("lt", m.group(0), line, i, i + m.end()))
                i += m.end()
                continue
        if c.isalpha() or c == "_":
            m = re.match(r"(?:r#)?[A-Za-z_][A-Za-z0-9_]*", text[i : i + 300])
            assert m is not None
            toks.append(("id", m.group(0), line, i, i + m.end()))
            i += m.end()
            continue
        if c.isdigit():
            m = re.match(r"[0-9][0-9A-Za-z_]*(?:\.[0-9][0-9A-Za-z_]*)?", text[i : i + 100])
            assert m is not None
            toks.append(("num", m.group(0), line, i, i + m.end()))
            i += m.end()
            continue
        toks.append(("p", c, line, i, i + 1))
        i += 1
    return toks


def skip_delim(toks: list[tuple[str, str, int, int, int]], idx: int, open_ch: str, close_ch: str) -> int:
    depth, n = 0, len(toks)
    while idx < n:
        if toks[idx][0] == "p" and toks[idx][1] == open_ch:
            depth += 1
        elif toks[idx][0] == "p" and toks[idx][1] == close_ch:
            depth -= 1
            if depth == 0:
                return idx
        idx += 1
    return n - 1


def extract_attr(text: str, toks: list[tuple[str, str, int, int, int]], start_idx: int) -> tuple[bool, str, int]:
    if start_idx + 1 < len(toks) and toks[start_idx + 1][1] == "!":
        if start_idx + 2 < len(toks) and toks[start_idx + 2][1] == "[":
            end_idx = skip_delim(toks, start_idx + 2, "[", "]")
            return True, text[toks[start_idx][3] : toks[end_idx][4]], end_idx
        return True, "", start_idx
    if start_idx + 1 < len(toks) and toks[start_idx + 1][1] == "[":
        end_idx = skip_delim(toks, start_idx + 1, "[", "]")
        return False, text[toks[start_idx][3] : toks[end_idx][4]], end_idx
    return False, "", start_idx


def parse_attrs(attrs: list[str]) -> tuple[bool, bool, str | None, bool, str | None, list[str]]:
    is_test = False
    is_ignore = False
    ignore_reason: str | None = None
    should_panic = False
    path_attr: str | None = None
    cfg_features: list[str] = []
    for raw in attrs:
        inner = raw[2:-1].strip()
        if inner in ("test", "core::prelude::v1::test", "std::prelude::v1::test"):
            is_test = True
        if inner == "ignore":
            is_ignore = True
        else:
            im = re.match(r"^ignore\s*=\s*(.+)$", inner, re.S)
            if im:
                is_ignore = True
                ignore_reason = im.group(1).strip()
                if len(ignore_reason) >= 2 and ignore_reason[0] == '"' and ignore_reason[-1] == '"':
                    ignore_reason = ignore_reason[1:-1]
        if inner == "should_panic" or inner.startswith("should_panic("):
            should_panic = True
        pm = re.match(r'^path\s*=\s*"([^"]+)"$', inner)
        if pm:
            path_attr = pm.group(1)
        if inner.startswith("cfg(") and "not(" not in inner:
            for fm in re.finditer(r'feature\s*=\s*"([^"]+)"', inner):
                cfg_features.append(fm.group(1))
    return is_test, is_ignore, ignore_reason, should_panic, path_attr, cfg_features


def preceding_doc_comment_text(lines: list[str], first_attr_line_1based: int) -> str:
    idx = first_attr_line_1based - 2
    collected = []
    while idx >= 0:
        st = lines[idx].strip()
        if st.startswith("///") or st.startswith("//"):
            collected.append(lines[idx])
            idx -= 1
        else:
            break
    collected.reverse()
    return "\n".join(collected)


def parse_target_tests(
    wt: Path,
    file_path: Path,
    is_crate_root: bool,
    mod_prefix: list[str],
    inherited_features: list[str],
    visited_files: set[Path],
) -> list[dict[str, Any]]:
    file_path = file_path.resolve()
    rel_str = str(file_path.relative_to(wt))
    assert "holdout" not in rel_str.lower() and "confirmatory" not in rel_str.lower(), (
        f"OQ-6 guard refused reading protected path: {rel_str}"
    )
    if file_path in visited_files:
        return []
    visited_files.add(file_path)

    text = file_path.read_text(encoding="utf-8")
    lines = text.splitlines()
    toks = tokenize_rust(text)
    n = len(toks)
    results: list[dict[str, Any]] = []
    test_macros: dict[str, bool] = {}

    def walk_block(start_i: int, end_i: int, cur_mods: list[str], cur_feats: list[str], cur_is_root: bool) -> None:
        i = start_i
        pending_attrs: list[str] = []
        pending_start_byte: int | None = None
        pending_start_line: int | None = None
        while i < end_i:
            kind, val, line, sb, _eb = toks[i]
            if kind == "p" and val == "#":
                is_inner, attr_txt, close_i = extract_attr(text, toks, i)
                if not is_inner and attr_txt:
                    if pending_start_byte is None:
                        pending_start_byte = sb
                        pending_start_line = line
                    pending_attrs.append(attr_txt)
                i = close_i + 1
                continue

            if kind == "id" and val == "macro_rules" and i + 2 < end_i and toks[i + 1][1] == "!" and toks[i + 2][0] == "id":
                mname = toks[i + 2][1]
                k = i + 3
                if k < end_i and toks[k][0] == "p" and toks[k][1] in "{([":
                    oc = toks[k][1]
                    cc = {"{": "}", "(": ")", "[": "]"}[oc]
                    end_m = skip_delim(toks, k, oc, cc)
                    mtxt = text[toks[k][3] : toks[end_m][4]]
                    if "#[test]" in mtxt:
                        test_macros[mname] = "#[ignore" in mtxt
                    i = end_m + 1
                    if i < end_i and toks[i][1] == ";":
                        i += 1
                    pending_attrs, pending_start_byte, pending_start_line = [], None, None
                    continue

            if kind == "id" and val in test_macros and i + 2 < end_i and toks[i + 1][1] == "!" and toks[i + 2][1] in "({[":
                oc = toks[i + 2][1]
                cc = {"{": "}", "(": ")", "[": "]"}[oc]
                end_m = skip_delim(toks, i + 2, oc, cc)
                if i + 3 < end_m and toks[i + 3][0] == "id":
                    fn_name = toks[i + 3][1]
                    full_name = "::".join(cur_mods + [fn_name])
                    inv_txt = text[sb : toks[end_m][4]]
                    doc_txt = preceding_doc_comment_text(lines, line)
                    check_txt = (doc_txt + "\n" + inv_txt + "\n" + full_name).lower()
                    oq6_terms = [t for t in ("holdout", "confirmatory") if t in check_txt]
                    results.append(
                        {
                            "fn_name": fn_name,
                            "full_test_name": full_name,
                            "is_ignored": test_macros[val],
                            "ignore_reason": None,
                            "should_panic": False,
                            "cfg_features": sorted(set(cur_feats)),
                            "source_file": rel_str,
                            "line": line,
                            "end_line": toks[end_m][2],
                            "via_macro": val,
                            "oq6_mentions": oq6_terms,
                            "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING" if oq6_terms else "CLEAR_PRE_OQ6",
                        }
                    )
                i = end_m + 1
                if i < end_i and toks[i][1] == ";":
                    i += 1
                pending_attrs, pending_start_byte, pending_start_line = [], None, None
                continue

            if kind == "id" and val in ("pub", "async", "unsafe", "const", "extern", "default"):
                if val == "pub" and i + 1 < end_i and toks[i + 1][1] == "(":
                    i = skip_delim(toks, i + 1, "(", ")") + 1
                    continue
                if val == "extern" and i + 1 < end_i and toks[i + 1][0] == "lit":
                    i += 2
                    continue
                i += 1
                continue

            if kind == "id" and val == "mod" and i + 1 < end_i and toks[i + 1][0] == "id":
                mname = toks[i + 1][1]
                _, _, _, _, path_attr, mod_feats = parse_attrs(pending_attrs)
                next_feats = cur_feats + mod_feats
                pending_attrs, pending_start_byte, pending_start_line = [], None, None
                if i + 2 < end_i and toks[i + 2][1] == "{":
                    end_b = skip_delim(toks, i + 2, "{", "}")
                    walk_block(i + 3, end_b, cur_mods + [mname], next_feats, False)
                    i = end_b + 1
                    continue
                if i + 2 < end_i and toks[i + 2][1] == ";":
                    if path_attr is not None:
                        cand1 = file_path.parent / path_attr
                        rel_inline = cur_mods[len(mod_prefix) :]
                        cand2 = (file_path.parent.joinpath(*rel_inline) / path_attr) if rel_inline else cand1
                        target_f = cand1 if cand1.exists() else cand2
                    else:
                        base_dir = (
                            file_path.parent
                            if (cur_is_root or file_path.name in ("lib.rs", "main.rs", "mod.rs"))
                            else (file_path.parent / file_path.stem)
                        )
                        rel_inline = cur_mods[len(mod_prefix) :]
                        if rel_inline:
                            base_dir = base_dir.joinpath(*rel_inline)
                        c1 = base_dir / f"{mname}.rs"
                        c2 = base_dir / mname / "mod.rs"
                        target_f = c1 if c1.exists() else c2
                    if target_f.exists():
                        results.extend(
                            parse_target_tests(wt, target_f, False, cur_mods + [mname], next_feats, visited_files)
                        )
                    i += 3
                    continue

            if kind == "id" and val == "fn" and i + 1 < end_i and toks[i + 1][0] == "id":
                fn_name = toks[i + 1][1]
                is_test, is_ignore, ignore_reason, should_panic, _, fn_feats = parse_attrs(pending_attrs)
                attr_sb = pending_start_byte if pending_start_byte is not None else sb
                attr_line = pending_start_line if pending_start_line is not None else line
                pending_attrs, pending_start_byte, pending_start_line = [], None, None
                k, pdepth, body_open = i + 2, 0, None
                while k < end_i:
                    if toks[k][0] == "p" and toks[k][1] in "([":
                        pdepth += 1
                    elif toks[k][0] == "p" and toks[k][1] in ")]":
                        pdepth -= 1
                    elif toks[k][0] == "p" and toks[k][1] == ";" and pdepth == 0:
                        k += 1
                        break
                    elif toks[k][0] == "p" and toks[k][1] == "{" and pdepth == 0:
                        body_open = k
                        break
                    k += 1
                if body_open is not None:
                    body_close = skip_delim(toks, body_open, "{", "}")
                    if is_test or is_ignore:
                        full_name = "::".join(cur_mods + [fn_name])
                        snippet = text[attr_sb : toks[body_close][4]]
                        doc_txt = preceding_doc_comment_text(lines, attr_line)
                        check_txt = (doc_txt + "\n" + snippet + "\n" + full_name).lower()
                        oq6_terms = [t for t in ("holdout", "confirmatory") if t in check_txt]
                        results.append(
                            {
                                "fn_name": fn_name,
                                "full_test_name": full_name,
                                "is_ignored": is_ignore,
                                "ignore_reason": ignore_reason,
                                "should_panic": should_panic,
                                "cfg_features": sorted(set(cur_feats + fn_feats)),
                                "source_file": rel_str,
                                "line": line,
                                "end_line": toks[body_close][2],
                                "via_macro": None,
                                "oq6_mentions": oq6_terms,
                                "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING" if oq6_terms else "CLEAR_PRE_OQ6",
                            }
                        )
                    i = body_close + 1
                    continue
                i = k
                continue

            if kind == "p" and val == "{":
                i = skip_delim(toks, i, "{", "}") + 1
                pending_attrs, pending_start_byte, pending_start_line = [], None, None
                continue
            if kind == "p" and val == ";":
                i += 1
                pending_attrs, pending_start_byte, pending_start_line = [], None, None
                continue
            i += 1

    walk_block(0, n, mod_prefix, inherited_features, is_crate_root)
    return results


def static_workspace_metadata(wt: Path) -> dict[str, dict[str, Any]]:
    """Build workspace package/target metadata purely from Cargo.toml + filesystem (zero `cargo` calls)."""
    ws_manifest = tomllib.loads((wt / "Cargo.toml").read_text(encoding="utf-8"))
    members = ws_manifest["workspace"]["members"]
    member_names: set[str] = set()
    raw_pkgs: list[tuple[str, Path, dict[str, Any]]] = []
    for rel in members:
        mdir = wt / rel
        ct = tomllib.loads((mdir / "Cargo.toml").read_text(encoding="utf-8"))
        pname = ct["package"]["name"]
        member_names.add(pname)
        raw_pkgs.append((rel, mdir, ct))

    packages: dict[str, dict[str, Any]] = {}
    for rel, mdir, ct in raw_pkgs:
        pname = ct["package"]["name"]
        deps: set[str] = set()
        dev_enabled_features: set[str] = set()
        for sec in ("dependencies", "dev-dependencies", "build-dependencies"):
            for dep_k, dep_v in ct.get(sec, {}).items():
                dep_name = dep_v.get("package", dep_k) if isinstance(dep_v, dict) else dep_k
                if dep_name in member_names:
                    deps.add(dep_name)
                if sec in ("dependencies", "dev-dependencies") and dep_name == pname and isinstance(dep_v, dict):
                    dev_enabled_features.update(dep_v.get("features", []))
        # Also detect features enabled by default
        dev_enabled_features.update(ct.get("features", {}).get("default", []))
        req_feat_map = {t["name"]: list(t.get("required-features", [])) for t in ct.get("test", [])}

        targets_detail: list[dict[str, Any]] = []
        has_lib = (mdir / "src/lib.rs").exists()
        if has_lib:
            targets_detail.append(
                {"target": "lib", "kind": "lib", "path": mdir / "src/lib.rs", "required_features": []}
            )
        if ct.get("bin"):
            for b in ct["bin"]:
                targets_detail.append(
                    {
                        "target": f"bin:{b['name']}",
                        "kind": "bin",
                        "path": mdir / b["path"],
                        "required_features": list(b.get("required-features", [])),
                    }
                )
        else:
            if (mdir / "src/main.rs").exists():
                targets_detail.append(
                    {"target": f"bin:{pname}", "kind": "bin", "path": mdir / "src/main.rs", "required_features": []}
                )
            if (mdir / "src/bin").exists():
                for bf in sorted((mdir / "src/bin").glob("*.rs")):
                    targets_detail.append(
                        {"target": f"bin:{bf.stem}", "kind": "bin", "path": bf, "required_features": []}
                    )
        test_stems: list[str] = []
        if (mdir / "tests").exists():
            for tf in sorted((mdir / "tests").glob("*.rs")):
                assert "holdout" not in tf.name.lower() and "confirmatory" not in tf.name.lower()
                test_stems.append(tf.stem)
                targets_detail.append(
                    {
                        "target": tf.stem,
                        "kind": "test",
                        "path": tf,
                        "required_features": req_feat_map.get(tf.stem, []),
                    }
                )

        # Count doc-test code fences in src/ if lib exists
        doc_code_fences = 0
        if has_lib:
            for rs in sorted((mdir / "src").rglob("*.rs")):
                in_fence = False
                for line in rs.read_text(encoding="utf-8").splitlines():
                    st = line.strip()
                    if st.startswith("///") or st.startswith("//!"):
                        if st[3:].strip().startswith("```"):
                            in_fence = not in_fence
                            if in_fence:
                                doc_code_fences += 1

        packages[pname] = {
            "dir": rel,
            "deps": sorted(deps - {pname}),
            "has_lib": has_lib,
            "doc_code_fences": doc_code_fences,
            "dev_enabled_features": sorted(dev_enabled_features),
            "declared_features": sorted(ct.get("features", {}).keys()),
            "tests": sorted(test_stems),
            "targets": sorted({t["target"] for t in targets_detail}),
            "targets_detail": targets_detail,
        }
    return packages


# ---------------------------------------------------------------------------
# Pre-captured Negative Controls & Ignored-Reachability Log Verification
# ---------------------------------------------------------------------------


def verify_precaptured_logs(logs_dir: Path) -> dict[str, Any]:
    exits_path = logs_dir / "q30_exits.txt"
    exits: dict[str, int] = {}
    for line in exits_path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if "=" in line:
            k, v = line.split("=", 1)
            exits[k.strip()] = int(v.strip())

    check_ign_path = logs_dir / "q30_check_ignored.log"
    check_ign_text = check_ign_path.read_text(encoding="utf-8").strip()
    m_ci = re.match(r"^(\d+) ignored tests: (\d+) reachable from CI, (\d+) documented exclusion\(s\)$", check_ign_text)
    assert m_ci is not None, f"Unexpected check_ignored log format: {check_ign_text!r}"
    assert exits.get("check_ignored_exit") == 0, f"check_ignored_exit != 0: {exits}"
    ci_total, ci_reachable, ci_excluded = int(m_ci.group(1)), int(m_ci.group(2)), int(m_ci.group(3))
    assert ci_total == ci_reachable and ci_excluded == 0

    neg_results = []
    for spec in NEG_CONTROL_SPECS:
        lpath = logs_dir / spec["log_filename"]
        ltext = lpath.read_text(encoding="utf-8")
        actual_exit = exits.get(spec["exit_key"])
        sig_found = spec["expected_signature"] in ltext
        test_failed_line = f"test {spec['full_test_name']} ... FAILED" in ltext
        summary_failed = "test result: FAILED. 0 passed; 1 failed;" in ltext
        panic_line = next((ln.strip() for ln in ltext.splitlines() if "panicked at " in ln), None)
        assert actual_exit == spec["expected_exit_code"], f"{spec['id']} exit mismatch: {actual_exit}"
        assert sig_found, f"{spec['id']} missing exact failure signature!"
        assert test_failed_line and summary_failed, f"{spec['id']} did not record exact 1-failed summary!"
        neg_results.append(
            {
                "id": spec["id"],
                "package": spec["package"],
                "target": spec["target"],
                "full_test_name": spec["full_test_name"],
                "workflow_step": spec["workflow_step"],
                "log_path": str(lpath),
                "log_digest": sha256_file(lpath),
                "exit_code": actual_exit,
                "expected_exit_code": spec["expected_exit_code"],
                "expected_signature": spec["expected_signature"],
                "signature_matched": sig_found,
                "test_failed_line_verified": test_failed_line,
                "summary_zero_passed_one_failed": summary_failed,
                "panic_location": panic_line,
                "gate_verdict": "PASS_NEGATIVE_CONTROL_FAILS_WITH_EXACT_SIGNATURE",
            }
        )

    return {
        "exits_file": {"path": str(exits_path), "values": exits, **sha256_file(exits_path)},
        "check_ignored_ci": {
            "path": str(check_ign_path),
            "exit_code": exits["check_ignored_exit"],
            "stdout": check_ign_text,
            "reported_ignored_total": ci_total,
            "reported_reachable": ci_reachable,
            "reported_excluded": ci_excluded,
            **sha256_file(check_ign_path),
        },
        "negative_controls": neg_results,
        "all_negative_controls_verified": len(neg_results) == 2
        and all(r["signature_matched"] and r["exit_code"] == 101 for r in neg_results),
    }


# ---------------------------------------------------------------------------
# Non-destructive `select_tests.py` Full-Mode Verification (ZERO `cargo` calls)
# ---------------------------------------------------------------------------


def audit_select_tests_full_mode(
    wt: Path, run_dir: Path, static_pkgs: dict[str, dict[str, Any]], head_sha: str
) -> dict[str, Any]:
    sys.path.insert(0, str(wt / "tools/ci"))
    import select_tests  # type: ignore

    # 1. Run built-in pure-Python self_test() (no cargo, only tempdir git diff --no-index)
    self_test_rc = select_tests.self_test()
    assert self_test_rc == 0, f"select_tests.self_test() failed with rc={self_test_rc}"

    # 2. Non-destructively simulate full-mode `select()` using our static Cargo.toml workspace
    #    resolver (so ZERO `cargo metadata` invocations occur) and write outputs strictly in run_dir.
    select_pkgs_stub = {
        name: {
            "dir": info["dir"],
            "deps": info["deps"],
            "tests": info["tests"],
            "targets": info["targets"],
        }
        for name, info in static_pkgs.items()
    }

    orig_workspace = select_tests.workspace
    orig_repo_root = select_tests.repo_root
    baseline_path = run_dir / "q30_empty_baseline.json"
    baseline_path.write_text(
        canonical_json({"base": None, "run_id": None, "failed": [], "map_path": None, "note": "Q30 synthetic empty baseline"}),
        encoding="utf-8",
    )

    normal_sel_path = run_dir / "q30_normal_5crate_selection.json"
    ignored_sel_path = run_dir / "q30_ignored_7crate_selection.json"

    try:
        select_tests.workspace = lambda _root: select_pkgs_stub
        select_tests.repo_root = lambda: str(wt)

        # Capture stdout from finish() so our stdout stays clean
        class _Args:
            def __init__(self, **kw: Any):
                self.__dict__.update(kw)

        rc_norm = select_tests.select(
            _Args(
                baseline=str(baseline_path),
                head=head_sha,
                scope=list(PRODUCTION_NORMAL_5),
                workflow_file=".github/workflows/production.yml",
                full="true",
                profile="dev",
                out=str(normal_sel_path),
            )
        )
        assert rc_norm == 0
        rc_ign = select_tests.select(
            _Args(
                baseline=str(baseline_path),
                head=head_sha,
                scope=list(IGNORED_CI_7),
                workflow_file=".github/workflows/ignored-tests.yml",
                full="true",
                profile="measurement",
                out=str(ignored_sel_path),
            )
        )
        assert rc_ign == 0
    finally:
        select_tests.workspace = orig_workspace
        select_tests.repo_root = orig_repo_root

    norm_sel = json.loads(normal_sel_path.read_text(encoding="utf-8"))
    ign_sel = json.loads(ignored_sel_path.read_text(encoding="utf-8"))

    assert norm_sel["mode"] == "full" and sorted(norm_sel["packages"].keys()) == sorted(PRODUCTION_NORMAL_5)
    assert all(v["all"] and v["lib"] and v["doc"] for v in norm_sel["packages"].values())
    assert ign_sel["mode"] == "full" and sorted(ign_sel["packages"].keys()) == sorted(IGNORED_CI_7)
    assert all(v["all"] and v["lib"] and v["doc"] for v in ign_sel["packages"].values())

    norm_units = select_tests.units(norm_sel, select_pkgs_stub)
    ign_units = select_tests.units(ign_sel, select_pkgs_stub)
    # Note: select_tests.units() appends (pkg, "doc") even for rodas5p-cli which has no lib!
    cli_doc_unit_bug = ("rodas5p-cli", "doc") in ign_units

    skips = [s["full_test_name"] for s in NEG_CONTROL_SPECS]
    norm_cmds = select_tests.commands(norm_sel, "normal", "dev", [])
    ign_cmds = select_tests.commands(ign_sel, "ignored", "measurement", skips)

    # Verify `has()` logic for both negative control targets and a negative non-scope check
    def check_has(sel_obj: dict[str, Any], pkg: str, tgt: str) -> bool:
        entry = sel_obj["packages"].get(pkg)
        return bool(entry and (entry["all"] or tgt in entry["targets"]))

    has_nc1 = check_has(ign_sel, "rodas5p-integrators", "dense_wfiltered_contracts")
    has_nc2 = check_has(ign_sel, "rodas5p-integrators", "stage_clients_krylov_contracts")
    has_out_of_scope_cli_in_norm = check_has(norm_sel, "rodas5p-cli", "cli_contracts")
    assert has_nc1 and has_nc2 and not has_out_of_scope_cli_in_norm

    audit = {
        "self_test_exit_code": self_test_rc,
        "cargo_invoked": False,
        "repo_state_modified": False,
        "normal_5crate_full_mode": {
            "mode": norm_sel["mode"],
            "packages": list(PRODUCTION_NORMAL_5),
            "all_packages_full": True,
            "units_count": len(norm_units),
            "commands_without_coverage_count": len(norm_cmds),
            "sample_commands": [" ".join(c) for c in norm_cmds],
            "selection_file": str(normal_sel_path),
            "selection_sha256": sha256_file(normal_sel_path)["sha256"],
        },
        "ignored_7crate_full_mode": {
            "mode": ign_sel["mode"],
            "packages": list(IGNORED_CI_7),
            "all_packages_full": True,
            "units_count": len(ign_units),
            "commands_without_coverage_count": len(ign_cmds),
            "sample_commands": [" ".join(c) for c in ign_cmds],
            "has_nc1_dense_wfiltered_contracts": has_nc1,
            "has_nc2_stage_clients_krylov_contracts": has_nc2,
            "selection_file": str(ignored_sel_path),
            "selection_sha256": sha256_file(ignored_sel_path)["sha256"],
        },
        "selector_defects_discovered_by_static_audit": [
            {
                "id": "SEL-DEFECT-01",
                "severity": "HIGH",
                "location": "tools/ci/select_tests.py:784-846",
                "summary": "Non-resumable monolithic coverage runner writes outcome.json and map.json only after all targets complete; a wall-timeout SIGTERM loses 100% of progress and coverage.",
            },
            {
                "id": "SEL-DEFECT-02",
                "severity": "HIGH",
                "location": "tools/ci/select_tests.py:500-504,817-818",
                "summary": "No OQ-6 holdout/confirmatory exclusion guard; full mode blindly schedules every workspace test target including holdout tests if present on disk.",
            },
            {
                "id": "SEL-DEFECT-03",
                "severity": "MEDIUM",
                "location": "tools/ci/select_tests.py:101-118,825-835",
                "summary": "The 4 required-features [[test]] targets in rodas5p-integrators (audit0930_*, audit2_*) are scheduled without --features, emit no executable or .profraw, and are unconditionally recorded in coverage.lost.",
            },
            {
                "id": "SEL-DEFECT-04",
                "severity": "MEDIUM",
                "location": "tools/ci/select_tests.py:701-712",
                "summary": f"units() unconditionally appends (pkg, 'doc') for all packages with all=True, including bin-only rodas5p-cli (detected={cli_doc_unit_bug}), which has no src/lib.rs.",
            },
            {
                "id": "SEL-DEFECT-05",
                "severity": "MEDIUM",
                "location": "tools/ci/select_tests.py:671-677 & tools/check_ignored_tests_in_ci.py:34-43,80-85",
                "summary": "Subprocess --skip uses libtest substring matching (not --exact), and check_ignored_tests_in_ci.py uses a 3-line regex lookahead over all crates/**/*.rs without Rust tokenization, module-path qualification, or feature-gate awareness.",
            },
        ],
    }
    receipt_path = run_dir / "selector_full_mode_audit.json"
    receipt_path.write_text(canonical_json(audit), encoding="utf-8")
    return audit


# ---------------------------------------------------------------------------
# Historical Failure ID Mapping (exact IDs, current HEAD status, shard tags)
# ---------------------------------------------------------------------------


def build_historical_failure_map(
    wt: Path,
    all_tests: list[dict[str, Any]],
    oq6_info: dict[str, Any],
) -> dict[str, Any]:
    # Index parsed tests by (package, target, full_test_name) and (target, fn_name)
    by_key = {(t["package"], t["target"], t["full_test_name"]): t for t in all_tests}
    spatial_tests = [t for t in all_tests if t["package"] == "vigilode" and t["target"] == "spatial_adjoint_contracts"]

    # Check vigilode-bench current state on disk
    bench_toml = tomllib.loads((wt / "crates/vigilode-bench/Cargo.toml").read_text(encoding="utf-8"))
    bench_lock = tomllib.loads((wt / "crates/vigilode-bench/Cargo.lock").read_text(encoding="utf-8"))
    bench_ws_versions = {
        p["name"]: p["version"]
        for p in bench_lock.get("package", [])
        if p["name"] in ("vigilode", "rodas5p-core", "rodas5p-krylov", "rodas5p-integrators", "vigilode-bench")
    }

    def lookup(pkg: str, tgt: str, fn: str) -> dict[str, Any]:
        rec = by_key.get((pkg, tgt, fn))
        assert rec is not None, f"Historical test not found in static parse: {pkg}::{tgt}::{fn}"
        return {
            "package": pkg,
            "target": tgt,
            "full_test_name": fn,
            "source_file": rec["source_file"],
            "line": rec["line"],
            "is_ignored": rec["is_ignored"],
            "oq6_status": rec["oq6_status"],
            "present_in_static_parse": True,
        }

    # Verify the 3 on-disk B7 mutator tests now use TempOutput
    b7_temp_checks = {}
    for rel in (
        "crates/rodas5p-integrators/tests/production_audit_packet_local_certificate.rs",
        "crates/rodas5p-integrators/tests/production_audit_packet_unequal_reference.rs",
        "crates/rodas5p-core/tests/laguerre_component_export.rs",
    ):
        b7_temp_checks[rel] = "TempOutput::new" in (wt / rel).read_text(encoding="utf-8")

    # Confirm 4th B7 file is sparse-excluded OQ-6 protected (never opened!)
    prot_paths_set = {x["git_tree_path_metadata_only"] for x in oq6_info["protected_crate_test_targets_metadata_only"]}
    assert "crates/rodas5p-core/tests/laguerre_adjoint_holdout.rs" in prot_paths_set

    exact_test_failures = {
        "mol_cartesian::c1": {
            **lookup(
                "rodas5p-integrators",
                "mol_cartesian_contracts",
                "c1_helmholtz_solution_converges_at_second_order_for_every_boundary",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "B2",
            "category": "numerical",
            "assigned_dag_node": "P10",
            "status_at_head": "FAIL_PRESERVED",
            "detail": "Frozen r=1 Cartesian Helmholtz convergence order 1.7849 < 1.9; c1_secondary passes; r=2 opt-in does not close frozen r=1.",
        },
        "mol_reaction::c7": {
            **lookup(
                "rodas5p-integrators",
                "mol_reaction_contracts",
                "c7_reaction_diffusion_right_hand_sides_converge_at_second_order",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "B2",
            "category": "numerical",
            "assigned_dag_node": "P11",
            "status_at_head": "FAIL_PRESERVED",
            "detail": "Frozen r=1 reaction-diffusion RHS convergence order < 1.9; preserved untouched.",
        },
        "mol_sphere::c2": {
            **lookup(
                "rodas5p-integrators",
                "mol_sphere_contracts",
                "c2_second_order_away_from_the_poles_and_first_order_pole_rings",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "B2",
            "category": "numerical",
            "assigned_dag_node": "P12",
            "status_at_head": "FAIL_PRESERVED",
            "detail": "Frozen r=1 sphere sampled-band convergence order < 1.9; r=2 zonal transition-ring tradeoff disclosed separately.",
        },
        "ppsw1_6b::g3": {
            **lookup(
                "rodas5p-integrators",
                "ppsw1_6b_contracts",
                "g3_protected_sources_are_byte_identical",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "B3",
            "category": "provenance",
            "assigned_dag_node": "V14/V11",
            "status_at_head": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
            "vr2a_no_repin_preserved": True,
            "detail": "Legacy Epoch v1 pin on crates/rodas5p-integrators/src/sequential.rs preserved untouched without repinning.",
        },
        "ptsw2b::h2": {
            **lookup(
                "rodas5p-integrators",
                "ptsw2b_contracts",
                "h2_protected_sources_are_byte_identical",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "B3",
            "category": "provenance",
            "assigned_dag_node": "V14/V11",
            "status_at_head": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
            "vr2a_no_repin_preserved": True,
            "detail": "Legacy Epoch v1 pin on crates/rodas5p-integrators/src/sequential.rs preserved untouched without repinning.",
        },
        "imex_frg_router::d_a2": {
            **lookup(
                "vigilode",
                "imex_frg_router_contracts",
                "d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output",
            ),
            "blocker_ref_20261205": "B4",
            "blocker_ref_s01": "remediated_in_20261206",
            "category": "implementation",
            "assigned_dag_node": "V14",
            "status_at_head": "REMEDIATED_20261206_REVERIFY_IN_SHARD",
            "detail": "Failed in 20261205_full_gate with Unsupported(SeparableDenseInteriorControl); repaired in 341a123922 (5/5 passed in 20261206_blockers).",
        },
        "c5_measured_crossover_paired_interleaved_n800": {
            **lookup(
                "rodas5p-integrators",
                "ppsw1_linear_backend_contracts",
                "c5_measured_crossover_paired_interleaved",
            ),
            "blocker_ref_20261205": "B5",
            "blocker_ref_s01": "B5",
            "category": "incomplete+numerical_solver_exhaustion",
            "assigned_dag_node": "P20",
            "status_at_head": "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES_AT_N800",
            "detail": "Monolithic ignored test timed out after >4h24m (19,670s budget). Sharded per-dimension runner (20261206_owner_decisions) completed n=25..400 all OK and classified n=800 as dense 7/7 COMPLETE_OK vs 0/7 across 5 unpreconditioned matrix-free arms due to GMRES(600) exhaustion.",
            "sharded_runner_example": "crates/vigilode/examples/c5_profiled_sharded_runner.rs",
        },
        "spatial_adjoint_contracts_58_dev_timeout": {
            "package": "vigilode",
            "target": "spatial_adjoint_contracts",
            "parsed_test_count": len(spatial_tests),
            "oq6_deferred_subset_count": sum(1 for t in spatial_tests if t["oq6_status"] != "CLEAR_PRE_OQ6"),
            "pre_oq6_clear_subset_count": sum(1 for t in spatial_tests if t["oq6_status"] == "CLEAR_PRE_OQ6"),
            "source_file": "crates/vigilode/tests/spatial_adjoint_contracts.rs",
            "blocker_ref_20261205": "B4_extension_20261206",
            "blocker_ref_s01": "B4",
            "category": "incomplete+runtime_budget",
            "assigned_dag_node": "P20",
            "status_at_head": "DEV_CUMULATIVE_TIMEOUT_SHARDED_MEASUREMENT_58_OF_58_PASS",
            "detail": "58 tests (30 standard + 28 portfolio); dev-profile cumulative lower bound >676.99s + 175.9 MB stdout (no hang). Passes 58/58 in 332.0s via --profile measurement --exact per-test sharding (60s standard / 300s portfolio). In pre-OQ6 plan, 8 tests referencing holdout_box3/holdout_sphere* are quarantined to post_oq6_only.",
        },
        "vigilode_bench_msrv_1990_mismatch": {
            "package": "vigilode-bench",
            "manifest": "crates/vigilode-bench/Cargo.toml",
            "lockfile": "crates/vigilode-bench/Cargo.lock",
            "blocker_ref_20261205": "B6",
            "blocker_ref_s01": "B6",
            "category": "provenance+implementation",
            "historical_failure_20261205": "rust-version = '1.99.0' vs production.yml 1.94.1, and stale Cargo.lock pinning workspace crates at 0.2.0 vs 0.3.0-exp.2.",
            "current_head_rust_version": bench_toml["package"]["rust-version"],
            "current_head_lock_versions": bench_ws_versions,
            "aligned_with_1941_and_030exp2": (
                bench_toml["package"]["rust-version"] == "1.94.1"
                and all(
                    bench_ws_versions.get(k) == "0.3.0-exp.2"
                    for k in ("vigilode", "rodas5p-core", "rodas5p-krylov", "rodas5p-integrators")
                )
            ),
            "status_at_head": "REMEDIATED_20261206_58_OF_58_LOCKED_PASS_SEPARATE_WORKSPACE",
        },
        "tracked_file_mutator_tests_4": {
            "blocker_ref_20261205": "B7",
            "blocker_ref_s01": "B7",
            "category": "provenance",
            "status_at_head": "REMEDIATED_VIA_TEMPOUTPUT_IN_341a123922_HYGIENE_GUARD_REQUIRED",
            "mutators": [
                {
                    **lookup(
                        "rodas5p-integrators",
                        "production_audit_packet_local_certificate",
                        "frozen_unequal_frequency_fraction_reference",
                    ),
                    "mutated_tracked_file_20261205": "research/production_audit_20261018/evidence/continuation_a01_lcert/oracle_stdout.json",
                    "isolated_via_temp_output_at_head": b7_temp_checks[
                        "crates/rodas5p-integrators/tests/production_audit_packet_local_certificate.rs"
                    ],
                },
                {
                    **lookup(
                        "rodas5p-integrators",
                        "production_audit_packet_unequal_reference",
                        "fixed_unequal_frequency_fraction_reference",
                    ),
                    "mutated_tracked_file_20261205": "research/production_audit_20261018/evidence/continuation_a01_unequal_reference/oracle_stdout.json",
                    "isolated_via_temp_output_at_head": b7_temp_checks[
                        "crates/rodas5p-integrators/tests/production_audit_packet_unequal_reference.rs"
                    ],
                },
                {
                    **lookup(
                        "rodas5p-core",
                        "laguerre_component_export",
                        "export_components",
                    ),
                    "mutated_tracked_file_20261205": "research/py01_laguerre_component_export_20261011/COMPONENTS.json",
                    "isolated_via_temp_output_at_head": b7_temp_checks[
                        "crates/rodas5p-core/tests/laguerre_component_export.rs"
                    ],
                },
                {
                    "package": "rodas5p-core",
                    "target": "laguerre_adjoint_holdout",
                    "full_test_name": None,
                    "source_file_metadata_only": "crates/rodas5p-core/tests/laguerre_adjoint_holdout.rs",
                    "opened": False,
                    "exists_on_disk": False,
                    "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING",
                    "mutated_tracked_file_20261205": "research/py02_laguerre_adjoint_bound_20261011/PLANS.json",
                    "remediation_metadata_ref": "commit 341a1239222d17721e319c39c9abda23196a4f6d stat alongside crates/rodas5p-core/tests/support/temp_output.rs; content NOT inspected prior to OQ6.",
                },
            ],
        },
    }

    assert exact_test_failures["spatial_adjoint_contracts_58_dev_timeout"]["parsed_test_count"] == 58
    assert exact_test_failures["vigilode_bench_msrv_1990_mismatch"]["aligned_with_1941_and_030exp2"]
    assert all(b7_temp_checks.values())

    b1_to_b7_20261205 = [
        {
            "id": "B1",
            "stage_20261205": "stage1_fmt",
            "category": "implementation",
            "summary_20261205": "rustfmt --check failed (7 hunks in imex_frg_unified_suite.rs and prepared_sparse_interior_contracts.rs).",
            "status_at_head": "REMEDIATED_20261206_CONTINUOUS_CI_GATE",
        },
        {
            "id": "B2",
            "stage_20261205": "stage1_clippy",
            "category": "implementation",
            "summary_20261205": "clippy -D warnings failed on rodas5p-core (9) and vigilode (32), plus 85 in rodas5p-integrators.",
            "status_at_head": "REMEDIATED_20261206_0_DIAGNOSTICS_0_NEW_ALLOWS",
        },
        {
            "id": "B3",
            "stage_20261205": "stage3_docs_doctests_examples",
            "category": "implementation",
            "summary_20261205": "RUSTDOCFLAGS='-D warnings' cargo doc failed on vigilode (13 missing_docs + 2 intra-doc links).",
            "status_at_head": "REMEDIATED_20261206_CONTINUOUS_CI_GATE",
        },
        {
            "id": "B4",
            "stage_20261205": "stage2_normal_full",
            "category": "environment+incomplete+numerical+provenance+implementation",
            "summary_20261205": "debuginfo=2 disk overflow (110 GiB > 92 GiB); dev debug=0 18,000s timeout at vigilode::r2_preview_sphere_regression; 6 failing tests (mol_cartesian::c1, mol_reaction::c7, mol_sphere::c2, ppsw1_6b::g3, ptsw2b::h2, imex_frg_router::d_a2).",
            "status_at_head": "PARTIALLY_OPEN_MOL_R1_FAIL_PRESERVED_G3_H2_EPOCH_V1_SUPERSEDED_COVERAGE_SHARDED_PLAN_BUILT",
            "mapped_exact_ids": [
                "mol_cartesian::c1",
                "mol_reaction::c7",
                "mol_sphere::c2",
                "ppsw1_6b::g3",
                "ptsw2b::h2",
                "imex_frg_router::d_a2",
                "spatial_adjoint_contracts_58_dev_timeout",
            ],
        },
        {
            "id": "B5",
            "stage_20261205": "stage4_ignored_full",
            "category": "incomplete",
            "summary_20261205": "19,670s timeout inside rodas5p-integrators::ppsw1_linear_backend_contracts::c5_measured_crossover_paired_interleaved.",
            "status_at_head": "OPEN_N800_GMRES600_EXHAUSTION_SHARDED_PROTOCOL_DEFINED",
            "mapped_exact_ids": ["c5_measured_crossover_paired_interleaved_n800"],
        },
        {
            "id": "B6",
            "stage_20261205": "stage5_bench_crate",
            "category": "provenance+implementation",
            "summary_20261205": "crates/vigilode-bench/Cargo.toml rust-version='1.99.0' vs 1.94.1 and stale 0.2.0 Cargo.lock.",
            "status_at_head": "REMEDIATED_20261206_MSRV_1941_LOCK_030EXP2_VERIFIED",
            "mapped_exact_ids": ["vigilode_bench_msrv_1990_mismatch"],
        },
        {
            "id": "B7",
            "stage_20261205": "post_gate_worktree_hygiene",
            "category": "provenance",
            "summary_20261205": "4 tracked research/ JSON files mutated in-place during test execution.",
            "status_at_head": "REMEDIATED_VIA_TEMPOUTPUT_POST_SHARD_GIT_CLEAN_GUARD_ENFORCED",
            "mapped_exact_ids": ["tracked_file_mutator_tests_4"],
        },
    ]

    return {
        "blockers_b1_to_b7_canonical_20261205": b1_to_b7_20261205,
        "exact_historical_failure_ids": exact_test_failures,
        "s01_authority_reconciliation_note": (
            "FULL_RELEASE_GATE_RESULT.json (2026-12-05) numbers B1=fmt, B2=clippy, B3=rustdoc, "
            "B4=normal full (disk/timeout + 6 test failures), B5=ignored full c5 timeout, "
            "B6=bench MSRV/lockfile, B7=4 tracked-file mutators. S01/authority.json compressed "
            "remediated B1-B3 into S01-B1 and renumbered MOL/g3-h2/spatial_adjoint into S01-B2..B4; "
            "both indices are cross-referenced above so zero ambiguity remains."
        ),
    }


# ---------------------------------------------------------------------------
# Collision Analysis & Deterministic Resumable Shard Builder
# ---------------------------------------------------------------------------


def analyze_collisions(all_tests: list[dict[str, Any]]) -> dict[str, Any]:
    by_target: dict[tuple[str, str], list[dict[str, Any]]] = defaultdict(list)
    for t in all_tests:
        by_target[(t["package"], t["target"])].append(t)

    prefix_pairs = []
    substring_pairs = []
    for (pkg, tgt), items in sorted(by_target.items()):
        # Group by full_test_name; verify uniqueness within a single target binary
        counts = Counter(it["full_test_name"] for it in items)
        dups = {k: v for k, v in counts.items() if v > 1}
        assert not dups, f"Duplicate full_test_name inside single target {pkg}::{tgt}: {dups}"
        names = sorted(counts.keys())
        meta = {it["full_test_name"]: it for it in items}
        for i, n1 in enumerate(names):
            for j, n2 in enumerate(names):
                if i == j:
                    continue
                if n1 in n2:
                    is_pref = n2.startswith(n1)
                    rec = {
                        "package": pkg,
                        "target": tgt,
                        "shorter_selector": n1,
                        "longer_test": n2,
                        "is_prefix": is_pref,
                        "shorter_is_ignored": meta[n1]["is_ignored"],
                        "longer_is_ignored": meta[n2]["is_ignored"],
                        "same_ignored_mode": meta[n1]["is_ignored"] == meta[n2]["is_ignored"],
                        "shorter_oq6_status": meta[n1]["oq6_status"],
                        "longer_oq6_status": meta[n2]["oq6_status"],
                        "eliminated_by_exact": True,
                    }
                    substring_pairs.append(rec)
                    if is_pref:
                        prefix_pairs.append(rec)

    # Also verify the 2 ignored-tests.yml --skip strings match EXACTLY 1 unique test across all 7 crates
    skip_checks = {}
    for spec in NEG_CONTROL_SPECS:
        sk = spec["full_test_name"]
        hits = [
            f"{t['package']}::{t['target']}::{t['full_test_name']}"
            for t in all_tests
            if sk in t["full_test_name"]
        ]
        assert len(hits) == 1, f"Skip filter {sk} matched {len(hits)} tests: {hits}"
        skip_checks[sk] = {"matched_count": len(hits), "matched_tests": hits, "collateral_skip_count": 0}

    return {
        "within_target_duplicate_full_names": 0,
        "without_exact_prefix_collision_count": len(prefix_pairs),
        "without_exact_substring_collision_count": len(substring_pairs),
        "with_exact_regex_prefix_collision_count": 0,
        "with_exact_substring_collision_count": 0,
        "mandatory_exact_flag_proven_required": len(substring_pairs) > 0,
        "prefix_collisions_without_exact": prefix_pairs,
        "all_substring_collisions_without_exact": substring_pairs,
        "ignored_workflow_skip_substring_safety": skip_checks,
    }


def target_cli_args(target: str, target_kind: str) -> list[str]:
    if target_kind == "lib":
        return ["--lib"]
    if target_kind == "doc":
        return ["--doc"]
    if target_kind == "bin":
        return ["--bin", target.split(":", 1)[1]]
    return ["--test", target]


def build_resumable_shard_plan(
    all_tests: list[dict[str, Any]],
    static_pkgs: dict[str, dict[str, Any]],
    oq6_info: dict[str, Any],
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    # Identify canonical owner for multi-target #[path]-included source files
    src_targets: dict[tuple[str, int, str], list[tuple[str, str]]] = defaultdict(list)
    for t in all_tests:
        src_targets[(t["source_file"], t["line"], t["fn_name"])].append((t["package"], t["target"]))

    def canonical_owner(t: dict[str, Any]) -> str | None:
        tgts = sorted(set(src_targets[(t["source_file"], t["line"], t["fn_name"])]))
        if len(tgts) <= 1:
            return None
        # Prefer lib, then bin:rodas5p, then lexicographically first
        for preferred in (("vigilode", "lib"), ("rodas5p-cli", "bin:rodas5p")):
            if preferred in tgts:
                return f"{preferred[0]}::{preferred[1]}"
        return f"{tgts[0][0]}::{tgts[0][1]}"

    neg_keys = {(s["package"], s["target"], s["full_test_name"]): s for s in NEG_CONTROL_SPECS}
    hist_tag_map = {
        ("rodas5p-integrators", "mol_cartesian_contracts", "c1_helmholtz_solution_converges_at_second_order_for_every_boundary"): (
            "B4/mol_cartesian::c1",
            "FAIL_PRESERVED_HISTORICAL",
        ),
        ("rodas5p-integrators", "mol_reaction_contracts", "c7_reaction_diffusion_right_hand_sides_converge_at_second_order"): (
            "B4/mol_reaction::c7",
            "FAIL_PRESERVED_HISTORICAL",
        ),
        ("rodas5p-integrators", "mol_sphere_contracts", "c2_second_order_away_from_the_poles_and_first_order_pole_rings"): (
            "B4/mol_sphere::c2",
            "FAIL_PRESERVED_HISTORICAL",
        ),
        ("rodas5p-integrators", "ppsw1_6b_contracts", "g3_protected_sources_are_byte_identical"): (
            "B4/ppsw1_6b::g3",
            "HISTORICAL_EPOCH_V1_SUPERSEDED",
        ),
        ("rodas5p-integrators", "ptsw2b_contracts", "h2_protected_sources_are_byte_identical"): (
            "B4/ptsw2b::h2",
            "HISTORICAL_EPOCH_V1_SUPERSEDED",
        ),
        ("vigilode", "imex_frg_router_contracts", "d_a2_frg_pencil_selects_s04_dc1_on_mild_periodic_2d_and_supports_dense_output"): (
            "B4/imex_frg_router::d_a2",
            "PASS",
        ),
        ("rodas5p-integrators", "ppsw1_linear_backend_contracts", "c5_measured_crossover_paired_interleaved"): (
            "B5/c5_n800_gmres_exhaustion",
            "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES_AT_N800",
        ),
        ("rodas5p-integrators", "production_audit_packet_local_certificate", "frozen_unequal_frequency_fraction_reference"): (
            "B7/mutator_1_temp_output_isolated",
            "PASS",
        ),
        ("rodas5p-integrators", "production_audit_packet_unequal_reference", "fixed_unequal_frequency_fraction_reference"): (
            "B7/mutator_2_temp_output_isolated",
            "PASS",
        ),
        ("rodas5p-core", "laguerre_component_export", "export_components"): (
            "B7/mutator_3_temp_output_isolated",
            "PASS",
        ),
    }

    pkg_order = {p: idx for idx, p in enumerate(IGNORED_CI_7)}
    sorted_tests = sorted(
        all_tests,
        key=lambda t: (pkg_order[t["package"]], t["target_kind"], t["target"], t["full_test_name"]),
    )

    shards: list[dict[str, Any]] = []
    counters: Counter[str] = Counter()

    def next_id(prefix: str) -> str:
        counters[prefix] += 1
        return f"{prefix}-{counters[prefix]:04d}"

    def make_checkpoint_key(bucket: str, pkg: str, tgt: str, full_name: str | None, mode: str) -> str:
        payload = f"{bucket}|{pkg}|{tgt}|{full_name or '<TARGET>'}|{mode}"
        return sha256_bytes(payload.encode("utf-8"))[:16]

    # 1. Negative controls (2 independent CI gates)
    for spec in NEG_CONTROL_SPECS:
        t = next(
            x
            for x in sorted_tests
            if (x["package"], x["target"], x["full_test_name"])
            == (spec["package"], spec["target"], spec["full_test_name"])
        )
        assert t["is_ignored"] and t["oq6_status"] == "CLEAR_PRE_OQ6"
        argv = [
            "cargo",
            "test",
            "--profile",
            "measurement",
            "--locked",
            "-p",
            t["package"],
            "--test",
            t["target"],
            "--",
            "--ignored",
            "--exact",
            t["full_test_name"],
        ]
        shards.append(
            {
                "shard_id": spec["id"],
                "bucket": "pre_oq6_negative_controls",
                "suite": "ignored_7crate_negative_control",
                "shard_kind": "test_function_exact",
                "package": t["package"],
                "target": t["target"],
                "target_kind": t["target_kind"],
                "full_test_name": t["full_test_name"],
                "is_ignored": True,
                "exact_flag": True,
                "profile": "measurement",
                "explicit_features": [],
                "argv": argv,
                "env": FIXED_SINGLE_THREAD_ENV,
                "timeout_seconds": 1800,
                "expected_outcome": "FAIL_NEGATIVE_CONTROL_SIGNATURE",
                "expected_exit_code": spec["expected_exit_code"],
                "expected_signature": spec["expected_signature"],
                "oq6_status": "CLEAR_PRE_OQ6",
                "executable_before_oq6": True,
                "requires_owner_gate": None,
                "historical_ref": f"CI_NEG_CONTROL/{spec['id']}",
                "source_file": t["source_file"],
                "line": t["line"],
                "duplicate_compiled_source_owner": None,
                "checkpoint_key": make_checkpoint_key(
                    "pre_oq6_negative_controls", t["package"], t["target"], t["full_test_name"], "ignored"
                ),
            }
        )

    # 2. All other parsed test instances across 7 crates
    for t in sorted_tests:
        key = (t["package"], t["target"], t["full_test_name"])
        if key in neg_keys:
            continue

        dev_enabled = set(static_pkgs[t["package"]]["dev_enabled_features"])
        explicit_feats = sorted(set(t["required_features"] + t["cfg_features"]) - dev_enabled)
        owner = canonical_owner(t)
        hist_ref, exp_outcome = hist_tag_map.get(key, (None, "PASS"))
        if t["target"] == "spatial_adjoint_contracts" and hist_ref is None:
            hist_ref = "B4/spatial_adjoint_contracts_58_sharded"

        # Strict OQ-6 quarantine first (NEVER executable before owner OQ6!)
        if t["oq6_status"] == "OQ6_DEFERRED_UNTIL_OWNER_OPENING":
            sid = next_id("OQ6")
            shards.append(
                {
                    "shard_id": sid,
                    "bucket": "post_oq6_only",
                    "suite": "ignored_7crate" if t["is_ignored"] else (
                        "normal_5crate" if t["package"] in PRODUCTION_NORMAL_5 else "diagnostic_research_cli_2crate"
                    ),
                    "shard_kind": "test_function_oq6_deferred",
                    "package": t["package"],
                    "target": t["target"],
                    "target_kind": t["target_kind"],
                    "full_test_name": t["full_test_name"],
                    "is_ignored": t["is_ignored"],
                    "exact_flag": True,
                    "profile": "measurement" if t["is_ignored"] else "dev",
                    "explicit_features": explicit_feats,
                    "argv": None,
                    "deferred_argv_template_post_oq6": (
                        ["cargo", "test", "--locked"]
                        + (["--profile", "measurement"] if t["is_ignored"] else [])
                        + ["-p", t["package"]]
                        + (["--features", ",".join(explicit_feats)] if explicit_feats else [])
                        + target_cli_args(t["target"], t["target_kind"])
                        + ["--"]
                        + (["--ignored"] if t["is_ignored"] else [])
                        + ["--exact", t["full_test_name"]]
                    ),
                    "env": FIXED_SINGLE_THREAD_ENV,
                    "timeout_seconds": 300 if ("portfolio" in t["full_test_name"] or t["is_ignored"]) else 60,
                    "expected_outcome": "LOCKED_UNTIL_OQ6",
                    "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING",
                    "oq6_mentions": t["oq6_mentions"],
                    "executable_before_oq6": False,
                    "requires_owner_gate": "OQ6",
                    "historical_ref": hist_ref,
                    "source_file": t["source_file"],
                    "line": t["line"],
                    "duplicate_compiled_source_owner": owner,
                    "checkpoint_key": make_checkpoint_key(
                        "post_oq6_only", t["package"], t["target"], t["full_test_name"], "ignored" if t["is_ignored"] else "normal"
                    ),
                }
            )
            continue

        # Ignored tests (7-crate ignored-tests.yml scope)
        if t["is_ignored"]:
            sid = next_id("I")
            timeout = 600
            if key == ("rodas5p-integrators", "ppsw1_linear_backend_contracts", "c5_measured_crossover_paired_interleaved"):
                timeout = 1800
            argv = (
                ["cargo", "test", "--profile", "measurement", "--locked", "-p", t["package"]]
                + (["--features", ",".join(explicit_feats)] if explicit_feats else [])
                + target_cli_args(t["target"], t["target_kind"])
                + ["--", "--ignored", "--exact", t["full_test_name"]]
            )
            shards.append(
                {
                    "shard_id": sid,
                    "bucket": "pre_oq6_ignored_7crate",
                    "suite": "ignored_7crate",
                    "shard_kind": "test_function_exact",
                    "package": t["package"],
                    "target": t["target"],
                    "target_kind": t["target_kind"],
                    "full_test_name": t["full_test_name"],
                    "is_ignored": True,
                    "exact_flag": True,
                    "profile": "measurement",
                    "explicit_features": explicit_feats,
                    "argv": argv,
                    "env": FIXED_SINGLE_THREAD_ENV,
                    "timeout_seconds": timeout,
                    "expected_outcome": exp_outcome,
                    "oq6_status": "CLEAR_PRE_OQ6",
                    "executable_before_oq6": True,
                    "requires_owner_gate": None,
                    "historical_ref": hist_ref,
                    "source_file": t["source_file"],
                    "line": t["line"],
                    "duplicate_compiled_source_owner": owner,
                    "checkpoint_key": make_checkpoint_key(
                        "pre_oq6_ignored_7crate", t["package"], t["target"], t["full_test_name"], "ignored"
                    ),
                }
            )
            continue

        # Normal tests in the 5 production crates
        if t["package"] in PRODUCTION_NORMAL_5:
            if explicit_feats:
                bucket = "pre_oq6_explicit_feature_gated"
                sid = next_id("F")
                suite = "feature_matrix_5crate"
            else:
                bucket = "pre_oq6_normal_5crate"
                sid = next_id("N")
                suite = "normal_5crate"
            is_heavy_portfolio = (
                t["target"] in ("spatial_adjoint_contracts", "r2_preview_sphere_regression")
                and ("portfolio" in t["full_test_name"] or t["target"] == "r2_preview_sphere_regression")
            )
            profile = "measurement" if t["target"] == "spatial_adjoint_contracts" else "dev"
            timeout = 300 if is_heavy_portfolio else 60
            argv = (
                ["cargo", "test", "--locked"]
                + (["--profile", profile] if profile != "dev" else [])
                + ["-p", t["package"]]
                + (["--features", ",".join(explicit_feats)] if explicit_feats else [])
                + target_cli_args(t["target"], t["target_kind"])
                + ["--", "--exact", t["full_test_name"]]
            )
            shards.append(
                {
                    "shard_id": sid,
                    "bucket": bucket,
                    "suite": suite,
                    "shard_kind": "test_function_exact",
                    "package": t["package"],
                    "target": t["target"],
                    "target_kind": t["target_kind"],
                    "full_test_name": t["full_test_name"],
                    "is_ignored": False,
                    "exact_flag": True,
                    "profile": profile,
                    "recommended_profile_note": (
                        "Decision 3 sharded measurement profile avoids >677s dev cumulative timeout"
                        if t["target"] == "spatial_adjoint_contracts"
                        else None
                    ),
                    "explicit_features": explicit_feats,
                    "argv": argv,
                    "env": FIXED_SINGLE_THREAD_ENV,
                    "timeout_seconds": timeout,
                    "expected_outcome": exp_outcome,
                    "oq6_status": "CLEAR_PRE_OQ6",
                    "executable_before_oq6": True,
                    "requires_owner_gate": None,
                    "historical_ref": hist_ref,
                    "source_file": t["source_file"],
                    "line": t["line"],
                    "duplicate_compiled_source_owner": owner,
                    "checkpoint_key": make_checkpoint_key(
                        bucket, t["package"], t["target"], t["full_test_name"], "normal"
                    ),
                }
            )
            continue

        # Normal tests in the 2 non-production crates (rodas5p-fair-ab, rodas5p-cli)
        sid = next_id("R")
        argv = (
            ["cargo", "test", "--locked", "-p", t["package"]]
            + (["--features", ",".join(explicit_feats)] if explicit_feats else [])
            + target_cli_args(t["target"], t["target_kind"])
            + ["--", "--exact", t["full_test_name"]]
        )
        shards.append(
            {
                "shard_id": sid,
                "bucket": "diagnostic_research_cli_normal_2crate",
                "suite": "research_cli_2crate_normal",
                "shard_kind": "test_function_exact",
                "package": t["package"],
                "target": t["target"],
                "target_kind": t["target_kind"],
                "full_test_name": t["full_test_name"],
                "is_ignored": False,
                "exact_flag": True,
                "profile": "dev",
                "explicit_features": explicit_feats,
                "argv": argv,
                "env": FIXED_SINGLE_THREAD_ENV,
                "timeout_seconds": 120,
                "expected_outcome": exp_outcome,
                "oq6_status": "CLEAR_PRE_OQ6",
                "executable_before_oq6": True,
                "requires_owner_gate": None,
                "historical_ref": hist_ref,
                "source_file": t["source_file"],
                "line": t["line"],
                "duplicate_compiled_source_owner": owner,
                "checkpoint_key": make_checkpoint_key(
                    "diagnostic_research_cli_normal_2crate", t["package"], t["target"], t["full_test_name"], "normal"
                ),
            }
        )

    # 3. Doc-test shards for the 5 production library crates (rustdoc --doc does not take --exact per fence)
    for pkg in PRODUCTION_NORMAL_5:
        assert static_pkgs[pkg]["has_lib"]
        sid = next_id("D")
        shards.append(
            {
                "shard_id": sid,
                "bucket": "pre_oq6_normal_5crate_doc",
                "suite": "normal_5crate_doc",
                "shard_kind": "doctest_target",
                "package": pkg,
                "target": "doc",
                "target_kind": "doc",
                "full_test_name": None,
                "doc_code_fences_static": static_pkgs[pkg]["doc_code_fences"],
                "is_ignored": False,
                "exact_flag": False,
                "profile": "dev",
                "explicit_features": [],
                "argv": ["cargo", "test", "--locked", "-p", pkg, "--doc"],
                "env": FIXED_SINGLE_THREAD_ENV,
                "timeout_seconds": 300,
                "expected_outcome": "PASS",
                "oq6_status": "CLEAR_PRE_OQ6",
                "executable_before_oq6": True,
                "requires_owner_gate": None,
                "historical_ref": None,
                "source_file": f"{static_pkgs[pkg]['dir']}/src/lib.rs",
                "line": 1,
                "duplicate_compiled_source_owner": None,
                "checkpoint_key": make_checkpoint_key("pre_oq6_normal_5crate_doc", pkg, "doc", None, "doc"),
            }
        )

    # 4. Sparse-excluded OQ-6 protected test files under crates/ (metadata-only placeholders, NEVER opened)
    for prot in oq6_info["protected_crate_test_targets_metadata_only"]:
        sid = next_id("OQ6T")
        shards.append(
            {
                "shard_id": sid,
                "bucket": "post_oq6_only",
                "suite": "oq6_sparse_excluded_crate_test_target",
                "shard_kind": "oq6_sparse_excluded_target_placeholder",
                "package": prot["package"],
                "target": prot["target"],
                "target_kind": "test",
                "full_test_name": None,
                "is_ignored": None,
                "exact_flag": True,
                "profile": "post_oq6_owner_determined",
                "explicit_features": [],
                "argv": None,
                "env": FIXED_SINGLE_THREAD_ENV,
                "timeout_seconds": None,
                "expected_outcome": "LOCKED_UNTIL_OQ6",
                "oq6_status": "OQ6_DEFERRED_UNTIL_OWNER_OPENING",
                "oq6_mentions": ["protected_filename_sparse_excluded"],
                "executable_before_oq6": False,
                "requires_owner_gate": "OQ6",
                "historical_ref": (
                    "B7/mutator_4_oq6_protected_metadata_only"
                    if prot["target"] == "laguerre_adjoint_holdout"
                    else None
                ),
                "source_file": prot["git_tree_path_metadata_only"],
                "line": None,
                "duplicate_compiled_source_owner": None,
                "checkpoint_key": make_checkpoint_key(
                    "post_oq6_only", prot["package"], prot["target"], None, "oq6_sparse_target"
                ),
            }
        )

    # Strict self-verification invariants on shard plan
    shard_ids = [s["shard_id"] for s in shards]
    ckpt_keys = [s["checkpoint_key"] for s in shards]
    assert len(shard_ids) == len(set(shard_ids)), "Duplicate shard_id in shard plan!"
    assert len(ckpt_keys) == len(set(ckpt_keys)), "Duplicate checkpoint_key in shard plan!"

    test_instance_shards = [
        s for s in shards if s["shard_kind"] in ("test_function_exact", "test_function_oq6_deferred")
    ]
    assert len(test_instance_shards) == len(all_tests), (
        f"Bijection failure: shard test instances {len(test_instance_shards)} != parsed {len(all_tests)}"
    )
    for s in shards:
        if s["bucket"] == "post_oq6_only":
            assert s["executable_before_oq6"] is False and s["argv"] is None
            assert s["oq6_status"] == "OQ6_DEFERRED_UNTIL_OWNER_OPENING"
            assert s["requires_owner_gate"] == "OQ6"
        else:
            assert s["executable_before_oq6"] is True and isinstance(s["argv"], list)
            assert s["oq6_status"] == "CLEAR_PRE_OQ6"
            if s["shard_kind"] == "test_function_exact":
                assert s["exact_flag"] is True and "--exact" in s["argv"]
                fn_lower = (s["full_test_name"] or "").lower()
                sf_lower = (s["source_file"] or "").lower()
                assert "holdout" not in fn_lower and "confirmatory" not in fn_lower
                assert "holdout" not in sf_lower and "confirmatory" not in sf_lower

    bucket_counts = dict(sorted(Counter(s["bucket"] for s in shards).items()))
    summary = {
        "total_shards": len(shards),
        "test_instance_shards_total": len(test_instance_shards),
        "doctest_shards_total": sum(1 for s in shards if s["shard_kind"] == "doctest_target"),
        "oq6_sparse_excluded_target_placeholders": sum(
            1 for s in shards if s["shard_kind"] == "oq6_sparse_excluded_target_placeholder"
        ),
        "bucket_counts": bucket_counts,
        "all_executable_test_shards_use_exact": all(
            s["exact_flag"] and "--exact" in s["argv"]
            for s in shards
            if s["executable_before_oq6"] and s["shard_kind"] == "test_function_exact"
        ),
        "all_post_oq6_shards_locked_no_argv": all(
            (not s["executable_before_oq6"]) and (s["argv"] is None)
            for s in shards
            if s["bucket"] == "post_oq6_only"
        ),
        "resume_protocol": {
            "state_file_format": "append-only JSONL keyed by (shard_id, checkpoint_key)",
            "atomic_flush": "fsync after each completed shard; resume skips any shard_id present in checkpoint with terminal status",
            "post_shard_hygiene_check": "verify `git status --porcelain` unchanged after each shard to catch any B7 tracked-file mutation immediately",
            "disk_mitigation": "allow explicit disclosed CARGO_PROFILE_DEV_DEBUG=0 + CARGO_INCREMENTAL=0 when local NVMe < 150 GiB, or shard compilation per package",
        },
    }
    return shards, summary


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--wt", type=Path, default=Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213"))
    ap.add_argument(
        "--out",
        type=Path,
        default=Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213/research/vigilode_release/20261213_rc_dag_exec/nodes/Q30"),
    )
    ap.add_argument("--run", type=Path, default=Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/Q30"))
    ap.add_argument("--logs", type=Path, default=Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/logs"))
    args = ap.parse_args()

    wt = args.wt.resolve()
    out_dir = args.out.resolve()
    run_dir = args.run.resolve()
    logs_dir = args.logs.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    run_dir.mkdir(parents=True, exist_ok=True)

    head_sha = git_out(wt, "rev-parse", "HEAD")
    head_tree = git_out(wt, "rev-parse", "HEAD^{tree}")

    # 1. Strict OQ-6 isolation verification
    oq6_info = verify_oq6_isolation(wt)

    # 2. Audit required workflow / tooling / full-gate input files (digests + findings)
    audited_relpaths = [
        ".github/workflows/production.yml",
        ".github/workflows/ignored-tests.yml",
        "tools/ci/select_tests.py",
        "tools/check_ignored_tests_in_ci.py",
        "research/vigilode_release/20261205_full_gate/FULL_RELEASE_GATE_RESULT.json",
    ]
    audited_files = {rel: sha256_file(wt / rel) for rel in audited_relpaths}

    # 3. Static workspace metadata & module-tree test parsing across all 7 crates
    static_pkgs = static_workspace_metadata(wt)
    assert set(static_pkgs.keys()) == set(IGNORED_CI_7), f"Workspace member mismatch: {sorted(static_pkgs.keys())}"

    all_tests: list[dict[str, Any]] = []
    all_visited_files: set[Path] = set()
    for pkg in IGNORED_CI_7:
        for td in static_pkgs[pkg]["targets_detail"]:
            vis: set[Path] = set()
            parsed = parse_target_tests(wt, td["path"], True, [], list(td["required_features"]), vis)
            all_visited_files.update(vis)
            for item in parsed:
                item["package"] = pkg
                item["target"] = td["target"]
                item["target_kind"] = td["kind"]
                item["required_features"] = list(td["required_features"])
                all_tests.append(item)

    # Cross-check: verify 0 unvisited .rs files under src/+tests/ contain #[test] or #[ignore]
    unvisited_with_tests = []
    token_test_count = 0
    token_ignore_count = 0
    for pkg in IGNORED_CI_7:
        pdir = wt / static_pkgs[pkg]["dir"]
        for sub in ("src", "tests"):
            sd = pdir / sub
            if not sd.exists():
                continue
            for rs in sorted(sd.rglob("*.rs")):
                toks = tokenize_rust(rs.read_text(encoding="utf-8"))
                n_t = sum(
                    1
                    for i in range(len(toks) - 3)
                    if toks[i][:2] == ("p", "#")
                    and toks[i + 1][:2] == ("p", "[")
                    and toks[i + 2][:2] == ("id", "test")
                    and toks[i + 3][:2] == ("p", "]")
                )
                n_i = sum(
                    1
                    for i in range(len(toks) - 2)
                    if toks[i][:2] == ("p", "#")
                    and toks[i + 1][:2] == ("p", "[")
                    and toks[i + 2][:2] == ("id", "ignore")
                )
                token_test_count += n_t
                token_ignore_count += n_i
                if (n_t > 0 or n_i > 0) and rs.resolve() not in all_visited_files:
                    unvisited_with_tests.append(str(rs.relative_to(wt)))
    assert len(unvisited_with_tests) == 0, f"Unvisited files with tests: {unvisited_with_tests}"

    unique_src_defs = {(t["source_file"], t["line"], t["fn_name"]) for t in all_tests}
    unique_ign_defs = {(t["source_file"], t["line"], t["fn_name"]) for t in all_tests if t["is_ignored"]}
    macro_expansions = [t for t in all_tests if t["via_macro"] is not None]
    assert len(unique_ign_defs) == token_ignore_count, (
        f"Unique ignored defs {len(unique_ign_defs)} != token count {token_ignore_count}"
    )

    # Multi-target #[path] duplication reconciliation
    by_src_def: dict[tuple[str, int, str], list[tuple[str, str]]] = defaultdict(list)
    for t in all_tests:
        by_src_def[(t["source_file"], t["line"], t["fn_name"])].append((t["package"], t["target"]))
    multi_target_sources: dict[str, dict[str, Any]] = {}
    for (sf, _ln, _fn), tgts in by_src_def.items():
        if len(tgts) > 1:
            rec = multi_target_sources.setdefault(
                sf, {"unique_test_defs": 0, "unique_ignored_defs": 0, "targets": set(), "extra_compiled_instances": 0}
            )
            rec["unique_test_defs"] += 1
            rec["targets"].update(f"{p}::{t}" for p, t in tgts)
            rec["extra_compiled_instances"] += len(tgts) - 1
    for sf, rec in multi_target_sources.items():
        rec["unique_ignored_defs"] = len(
            {(t["source_file"], t["line"], t["fn_name"]) for t in all_tests if t["source_file"] == sf and t["is_ignored"]}
        )
        rec["targets"] = sorted(rec["targets"])

    # 4. Verify pre-captured logs (check_ignored_tests_in_ci + 2 negative controls)
    precaptured = verify_precaptured_logs(logs_dir)
    assert precaptured["check_ignored_ci"]["reported_ignored_total"] == len(unique_ign_defs), (
        f"check_ignored log {precaptured['check_ignored_ci']['reported_ignored_total']} != static unique ignored {len(unique_ign_defs)}"
    )

    # 5. Collision analysis
    collisions = analyze_collisions(all_tests)

    # 6. Historical failure ID mapping
    historical_map = build_historical_failure_map(wt, all_tests, oq6_info)

    # 7. Non-destructive select_tests.py full-mode verification
    selector_audit = audit_select_tests_full_mode(wt, run_dir, static_pkgs, head_sha)

    # 8. Build & emit deterministic resumable shard plan ($OUT/shard_plan.jsonl.gz)
    shards, shard_summary = build_resumable_shard_plan(all_tests, static_pkgs, oq6_info)
    shard_file_info = write_deterministic_jsonl_gz(out_dir / "shard_plan.jsonl.gz", shards)

    # Per-crate breakdown
    per_crate_summary: dict[str, Any] = {}
    for pkg in IGNORED_CI_7:
        pts = [t for t in all_tests if t["package"] == pkg]
        norm_pts = [t for t in pts if not t["is_ignored"]]
        ign_pts = [t for t in pts if t["is_ignored"]]
        oq6_pts = [t for t in pts if t["oq6_status"] == "OQ6_DEFERRED_UNTIL_OWNER_OPENING"]
        per_crate_summary[pkg] = {
            "in_production_normal_5": pkg in PRODUCTION_NORMAL_5,
            "in_ignored_ci_7": True,
            "has_lib": static_pkgs[pkg]["has_lib"],
            "doc_code_fences": static_pkgs[pkg]["doc_code_fences"],
            "on_disk_targets_count": len(static_pkgs[pkg]["targets"]),
            "compiled_test_instances_total": len(pts),
            "compiled_normal_instances": len(norm_pts),
            "compiled_ignored_instances": len(ign_pts),
            "unique_source_test_defs": len({(t["source_file"], t["line"], t["fn_name"]) for t in pts}),
            "unique_source_ignored_defs": len({(t["source_file"], t["line"], t["fn_name"]) for t in ign_pts}),
            "oq6_deferred_test_instances": len(oq6_pts),
            "oq6_sparse_excluded_test_files": sum(
                1 for x in oq6_info["protected_crate_test_targets_metadata_only"] if x["package"] == pkg
            ),
        }

    oq6_flagged_on_disk = [
        {
            "package": t["package"],
            "target": t["target"],
            "full_test_name": t["full_test_name"],
            "is_ignored": t["is_ignored"],
            "source_file": t["source_file"],
            "line": t["line"],
            "oq6_mentions": t["oq6_mentions"],
            "oq6_status": t["oq6_status"],
        }
        for t in sorted(all_tests, key=lambda x: (x["package"], x["target"], x["full_test_name"]))
        if t["oq6_status"] == "OQ6_DEFERRED_UNTIL_OWNER_OPENING"
    ]

    # 9. Emit coverage_plan.json (DAG artifact)
    coverage_plan = {
        "schema": "vigilode.rc.dag_exec.q30_coverage_plan.v1",
        "node": "Q30",
        "title": "회귀 실행기 보수 (Coverage Plan, Exact-Match Sharding & CI Audit)",
        "release_posture": "0.3.0-exp.2 HOLD",
        "source_commit": head_sha,
        "source_tree": head_tree,
        "audited_ci_and_gate_files": audited_files,
        "workflow_audit_summary": {
            "production_yml": {
                "toolchain": "1.94.1",
                "fmt_scope_4pkg": ["vigilode", "rodas5p-core", "rodas5p-krylov", "rodas5p-integrators"],
                "clippy_scope_2pkg": ["vigilode", "rodas5p-core"],
                "normal_test_scope_5pkg": list(PRODUCTION_NORMAL_5),
                "normal_test_timeout_minutes": 300,
                "docs_scope_2pkg": ["vigilode", "vigilode-coupled"],
                "bench_crate_runner": "ubuntu-24.04 (SUNDIALS 6.4.1), separate workspace crates/vigilode-bench/Cargo.toml --locked",
                "semver_job": "pull_request only, continue-on-error: true",
            },
            "ignored_tests_yml": {
                "toolchain": "1.94.1",
                "scope_7pkg": list(IGNORED_CI_7),
                "profile": "measurement",
                "timeout_minutes": 330,
                "reachability_gate": "tools/check_ignored_tests_in_ci.py",
                "independent_negative_controls": [s["full_test_name"] for s in NEG_CONTROL_SPECS],
                "main_step_skips": [s["full_test_name"] for s in NEG_CONTROL_SPECS],
            },
        },
        "oq6_isolation": oq6_info,
        "static_inventory": {
            "production_normal_5_crates": list(PRODUCTION_NORMAL_5),
            "ignored_ci_7_crates": list(IGNORED_CI_7),
            "raw_tokenized_test_attrs": token_test_count,
            "raw_tokenized_ignore_attrs": token_ignore_count,
            "macro_generated_test_expansions": {
                "count": len(macro_expansions),
                "macro_name": "sample_test",
                "source_file": "crates/vigilode/tests/release_prep_native_contracts.rs",
                "expanded_names": [t["full_test_name"] for t in macro_expansions],
            },
            "unique_source_test_defs_7crates": len(unique_src_defs),
            "unique_source_ignored_defs_7crates": len(unique_ign_defs),
            "compiled_test_instances_7crates": len(all_tests),
            "compiled_normal_instances_5crates": sum(
                1 for t in all_tests if t["package"] in PRODUCTION_NORMAL_5 and not t["is_ignored"]
            ),
            "compiled_ignored_instances_7crates": sum(1 for t in all_tests if t["is_ignored"]),
            "unvisited_files_with_tests": 0,
            "multi_target_path_included_sources": multi_target_sources,
            "reconciliation_formula": {
                "unique_source_defs": f"{token_test_count} raw #[test] - 1 macro_rules! body + {len(macro_expansions)} sample_test! expansions = {len(unique_src_defs)}",
                "compiled_instances": f"{len(unique_src_defs)} unique defs + {sum(r['extra_compiled_instances'] for r in multi_target_sources.values())} #[path] multi-target duplicates = {len(all_tests)}",
                "ignored_defs_vs_ci_script": f"{len(unique_ign_defs)} unique #[ignore] == {precaptured['check_ignored_ci']['reported_ignored_total']} check_ignored_tests_in_ci.py (176 in 20261205_full_gate included 3 ignored tests inside OQ-6 sparse-excluded holdout files)",
            },
            "per_crate": per_crate_summary,
            "oq6_flagged_on_disk_tests_count": len(oq6_flagged_on_disk),
            "oq6_flagged_on_disk_tests": oq6_flagged_on_disk,
        },
        "collision_audit": collisions,
        "precaptured_ci_and_negative_control_verification": precaptured,
        "select_tests_full_mode_audit": selector_audit,
        "historical_failure_mapping": historical_map,
        "shard_plan": {
            "artifact_relpath": "research/vigilode_release/20261213_rc_dag_exec/nodes/Q30/shard_plan.jsonl.gz",
            **shard_file_info,
            **shard_summary,
        },
    }
    cov_path = out_dir / "coverage_plan.json"
    cov_path.write_text(canonical_json(coverage_plan), encoding="utf-8")

    # 10. Emit raw_manifest.json
    raw_manifest = {
        "schema": "vigilode.rc.dag_exec.raw_manifest.v1",
        "node": "Q30",
        "source_commit": head_sha,
        "source_tree": head_tree,
        "argv": [
            "python3",
            "-B",
            "research/vigilode_release/20261213_rc_dag_exec/nodes/Q30/build_coverage_plan.py",
            "--wt",
            str(wt),
            "--out",
            str(out_dir),
            "--run",
            str(run_dir),
            "--logs",
            str(logs_dir),
        ],
        "cargo_invoked": False,
        "existing_wt_files_modified": 0,
        "oq6_protected_files_on_disk": 0,
        "oq6_protected_files_opened": 0,
        "artifact_file": "research/vigilode_release/20261213_rc_dag_exec/nodes/Q30/coverage_plan.json",
        "artifact_sha256": sha256_file(cov_path)["sha256"],
        "shard_plan_file": "research/vigilode_release/20261213_rc_dag_exec/nodes/Q30/shard_plan.jsonl.gz",
        "shard_plan_gzip_sha256": shard_file_info["gzip_sha256"],
        "shard_plan_uncompressed_sha256": shard_file_info["uncompressed_sha256"],
        "builder_script_sha256": sha256_file(out_dir / "build_coverage_plan.py")["sha256"],
        "precaptured_log_digests": {
            "q30_check_ignored.log": precaptured["check_ignored_ci"]["sha256"],
            "q30_neg_kill_gate.log": precaptured["negative_controls"][0]["log_digest"]["sha256"],
            "q30_neg_merged_hook.log": precaptured["negative_controls"][1]["log_digest"]["sha256"],
            "q30_exits.txt": precaptured["exits_file"]["sha256"],
        },
        "external_run_receipts": {
            "selector_full_mode_audit.json": sha256_file(run_dir / "selector_full_mode_audit.json")["sha256"],
            "q30_normal_5crate_selection.json": selector_audit["normal_5crate_full_mode"]["selection_sha256"],
            "q30_ignored_7crate_selection.json": selector_audit["ignored_7crate_full_mode"]["selection_sha256"],
        },
    }
    raw_manifest_path = out_dir / "raw_manifest.json"
    raw_manifest_path.write_text(canonical_json(raw_manifest), encoding="utf-8")

    # 11. Emit validation.json
    validation = {
        "schema": "vigilode.rc.dag_exec.validation.v1",
        "node": "Q30",
        "decision": "PASS",
        "checks": {
            "oq6_zero_protected_files_on_disk": oq6_info["protected_paths_on_disk_count"] == 0,
            "oq6_zero_protected_files_opened": oq6_info["protected_files_opened"] == 0,
            "oq6_all_mentions_and_sparse_targets_segregated_post_oq6_only": (
                shard_summary["all_post_oq6_shards_locked_no_argv"]
                and shard_summary["oq6_sparse_excluded_target_placeholders"] == 8
                and len(oq6_flagged_on_disk) == 61
            ),
            "static_parser_zero_unvisited_test_files": True,
            "static_ignored_173_exact_match_with_ci_script": (
                len(unique_ign_defs) == precaptured["check_ignored_ci"]["reported_ignored_total"] == 173
            ),
            "zero_regex_prefix_collisions_with_exact": (
                collisions["with_exact_regex_prefix_collision_count"] == 0
                and collisions["with_exact_substring_collision_count"] == 0
                and collisions["without_exact_prefix_collision_count"] == 2
                and collisions["without_exact_substring_collision_count"] == 7
            ),
            "ignored_workflow_skip_strings_zero_collateral_skips": all(
                v["collateral_skip_count"] == 0 for v in collisions["ignored_workflow_skip_substring_safety"].values()
            ),
            "negative_control_2_of_2_exact_signatures_verified": precaptured["all_negative_controls_verified"],
            "historical_b1_to_b7_and_exact_failure_ids_mapped": (
                len(historical_map["blockers_b1_to_b7_canonical_20261205"]) == 7
                and historical_map["exact_historical_failure_ids"]["spatial_adjoint_contracts_58_dev_timeout"][
                    "parsed_test_count"
                ]
                == 58
                and historical_map["exact_historical_failure_ids"]["vigilode_bench_msrv_1990_mismatch"][
                    "aligned_with_1941_and_030exp2"
                ]
            ),
            "select_tests_self_test_and_full_mode_passed_without_cargo": (
                selector_audit["self_test_exit_code"] == 0
                and selector_audit["normal_5crate_full_mode"]["all_packages_full"]
                and selector_audit["ignored_7crate_full_mode"]["all_packages_full"]
                and selector_audit["ignored_7crate_full_mode"]["has_nc1_dense_wfiltered_contracts"]
                and selector_audit["ignored_7crate_full_mode"]["has_nc2_stage_clients_krylov_contracts"]
            ),
            "shard_plan_bijection_and_exact_flag_verified": (
                shard_summary["test_instance_shards_total"] == len(all_tests)
                and shard_summary["all_executable_test_shards_use_exact"]
            ),
        },
        "claim_classifications": {
            "zero_regex_prefix_collision_under_exact": "derived_and_implementation_verified",
            "negative_control_2_of_2_signatures_preserved": "implementation_verified",
            "oq6_strict_quarantine_and_zero_access": "implementation_verified",
            "check_ignored_173_reconciled_with_static_parse": "implementation_verified",
            "select_tests_5_structural_gaps_documented": "implementation_verified",
            "full_post_oq6_ci_regression_execution": "blocked_until_V14_after_OQ6",
            "mol_r1_frozen_and_c5_n800_failures_preserved": "unresolved_assigned_P10_P11_P12_P20",
        },
    }
    assert all(validation["checks"].values()), f"Validation check failed: {validation['checks']}"
    validation_path = out_dir / "validation.json"
    validation_path.write_text(canonical_json(validation), encoding="utf-8")

    # 12. Emit review.json
    review = {
        "schema": "vigilode.rc.dag_exec.review.v1",
        "node": "Q30",
        "reviewer_note": (
            "Self-audit of Q30 coverage plan, static Rust module-tree test parser, collision proof, "
            "pre-captured negative control logs, select_tests.py full-mode audit, and historical B1..B7 mapping."
        ),
        "findings": [
            {
                "id": "Q30-OBS-01",
                "severity": "NONE",
                "detail": (
                    "All 7 substring collisions (2 prefix collisions: alg01_coupled_stage_target::export_base/_alg03 "
                    "and export_runs/_alg03; 5 non-prefix substring collisions including physical_event_contracts::holdout "
                    "vs precision_holdout) are completely eliminated by mandatory --exact in shard_plan.jsonl.gz."
                ),
            },
            {
                "id": "Q30-OBS-02",
                "severity": "MINOR_DOCUMENTED_FOR_J00_V14",
                "detail": (
                    "Audit of tools/ci/select_tests.py identified 5 concrete runner defects (non-resumable monolithic "
                    "outcome/map write, no OQ-6 guard, 4 required-features audit* targets unconditionally lost in coverage, "
                    "bin-only rodas5p-cli --doc unit appended in full mode, and substring --skip / 3-line regex in "
                    "check_ignored_tests_in_ci.py). Existing repo files remain untouched in Q30 per contract; shard_plan.jsonl.gz "
                    "provides the hardened resumable --exact replacement plan for J00/V14."
                ),
            },
            {
                "id": "Q30-OBS-03",
                "severity": "NONE",
                "detail": (
                    "Reconciled 4,146 unique source #[test] defs (4,139 raw tokens - 1 sample_test! macro def + 8 expansions) "
                    "with 4,250 compiled target instances (+90 from rodas5p-cli/src/stiff_benchmark.rs included via #[path] "
                    "in 7 targets, +14 from vigilode/src/fd.rs included in 2 targets) and 173 unique #[ignore] defs matching "
                    "q30_check_ignored.log 173/173 (delta vs 176 in 20261205_full_gate = 3 ignored tests inside OQ-6 sparse-excluded "
                    "holdout files, never opened)."
                ),
            },
        ],
        "verdict": "PASS_DEVELOPMENT_NODE",
    }
    review_path = out_dir / "review.json"
    review_path.write_text(canonical_json(review), encoding="utf-8")

    # Verify 4 distinct non-empty JSON digests
    four_files = [cov_path, raw_manifest_path, validation_path, review_path]
    digests = {p.name: sha256_file(p)["sha256"] for p in four_files}
    assert all(p.stat().st_size > 0 for p in four_files)
    assert len(set(digests.values())) == 4, f"Expected 4 distinct SHA-256 digests, got {digests}"

    print(
        canonical_json(
            {
                "node": "Q30",
                "status": "OK",
                "compiled_test_instances_7crates": len(all_tests),
                "unique_source_test_defs_7crates": len(unique_src_defs),
                "unique_source_ignored_defs_7crates": len(unique_ign_defs),
                "oq6_flagged_on_disk_tests": len(oq6_flagged_on_disk),
                "oq6_sparse_excluded_crate_test_targets": len(oq6_info["protected_crate_test_targets_metadata_only"]),
                "without_exact_prefix_collisions": collisions["without_exact_prefix_collision_count"],
                "without_exact_substring_collisions": collisions["without_exact_substring_collision_count"],
                "with_exact_collisions": 0,
                "shard_plan_rows": shard_file_info["rows"],
                "shard_plan_gzip_sha256": shard_file_info["gzip_sha256"],
                "four_json_digests": digests,
            }
        )
    )


if __name__ == "__main__":
    main()
