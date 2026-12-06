#!/usr/bin/env python3
"""Deterministic pure-Python AST/symbol-export extractor and verifier for
crates/rodas5p-integrators/src/lib.rs (Dual-Epoch v2 / G-E2-4).

Replaces the brittle 4-block literal substring deletion in legacy g3 with a
canonical sorted inventory of `(item_kind, visibility, canonical_path, cfg_predicate)`
tuples so formatting/whitespace re-wraps pass while any symbol deletion,
visibility downgrade, or undocumented `#[cfg(...)]` gating fails closed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any

MANIFEST_SCHEMA = "vigilode.lib-rs-symbol-export-manifest.v1"
SELF_TEST_SCHEMA = "vigilode.lib-rs-ast-self-test.v1"
VERIFY_SCHEMA = "vigilode.lib-rs-ast-verify.v1"
CANONICAL_DIGEST_FORMAT = (
    "sha256_of_sorted_lines(item_kind|visibility|canonical_path|cfg_predicate_or_NONE\\n)"
)
RESEARCH_GATES_CFG = '#[cfg(feature = "research-gates")]'


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def strip_comments(source: str) -> str:
    """Strip Rust // line comments (including /// and //!) and nested /* ... */
    block comments while preserving string literals verbatim."""
    out: list[str] = []
    i = 0
    n = len(source)
    while i < n:
        ch = source[i]
        if ch == '"':
            out.append(ch)
            i += 1
            while i < n:
                c = source[i]
                out.append(c)
                i += 1
                if c == "\\" and i < n:
                    out.append(source[i])
                    i += 1
                elif c == '"':
                    break
            continue
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            if i < n and source[i] == "\n":
                out.append("\n")
                i += 1
            continue
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    i += 1
            if depth != 0:
                raise ValueError("Unterminated block comment in Rust source")
            out.append(" ")
            continue
        out.append(ch)
        i += 1
    return "".join(out)


def _read_balanced(text: str, start: int, open_ch: str, close_ch: str) -> tuple[str, int]:
    """Read from `start` (pointing at `open_ch`) to matching `close_ch`,
    respecting string literals. Returns `(inner_text, index_after_close)`."""
    n = len(text)
    if start >= n or text[start] != open_ch:
        raise ValueError(f"Expected '{open_ch}' at offset {start}")
    depth = 1
    i = start + 1
    while i < n and depth > 0:
        c = text[i]
        if c == '"':
            i += 1
            while i < n:
                if text[i] == "\\" and i + 1 < n:
                    i += 2
                elif text[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            continue
        if c == open_ch:
            depth += 1
        elif c == close_ch:
            depth -= 1
            if depth == 0:
                return text[start + 1 : i], i + 1
        i += 1
    raise ValueError(f"Unbalanced '{open_ch}...{close_ch}' starting at offset {start}")


def _normalize_meta_tokens(expr: str) -> str:
    """Canonically format attribute metadata tokens (whitespace-insensitive outside strings)."""
    tokens: list[str] = []
    i = 0
    n = len(expr)
    while i < n:
        c = expr[i]
        if c.isspace():
            i += 1
            continue
        if c == '"':
            j = i + 1
            while j < n:
                if expr[j] == "\\" and j + 1 < n:
                    j += 2
                elif expr[j] == '"':
                    j += 1
                    break
                else:
                    j += 1
            tokens.append(expr[i:j])
            i = j
            continue
        if c.isalnum() or c == "_":
            j = i + 1
            while j < n and (expr[j].isalnum() or expr[j] == "_"):
                j += 1
            tokens.append(expr[i:j])
            i = j
            continue
        if c == ":" and i + 1 < n and expr[i + 1] == ":":
            tokens.append("::")
            i += 2
            continue
        tokens.append(c)
        i += 1

    out: list[str] = []
    for idx, tok in enumerate(tokens):
        if tok == "=":
            out.append(" = ")
        elif tok == ",":
            out.append(", ")
        elif tok in ("(", ")", "::"):
            out.append(tok)
        else:
            if idx > 0 and tokens[idx - 1] not in ("(", ",", "=", "::"):
                out.append(" ")
            out.append(tok)
    return "".join(out)


def normalize_cfg_attribute(attr_inner: str) -> str | None:
    """If `attr_inner` (contents of `#[...]`) is a `cfg(...)` predicate, return its
    canonical string `#[cfg(...)]`. Returns None for non-cfg attributes such as
    `#[expect(...)]`, `#[allow(...)]`, `#[cfg_attr(...)]`, or `#[doc = ...]`."""
    stripped = attr_inner.strip()
    if not stripped.startswith("cfg"):
        return None
    rest = stripped[3:].lstrip()
    if not rest.startswith("("):
        return None
    inner, end_idx = _read_balanced(rest, 0, "(", ")")
    if rest[end_idx:].strip():
        return None
    return f"#[cfg({_normalize_meta_tokens(inner)})]"


def _tokenize_statement(stmt: str) -> list[str]:
    """Tokenize a top-level `mod` or `use` statement (excluding trailing `;`)."""
    tokens: list[str] = []
    i = 0
    n = len(stmt)
    while i < n:
        c = stmt[i]
        if c.isspace():
            i += 1
            continue
        if c == ":" and i + 1 < n and stmt[i + 1] == ":":
            tokens.append("::")
            i += 2
            continue
        if c in "{}(),*":
            tokens.append(c)
            i += 1
            continue
        if c.isalpha() or c == "_":
            j = i + 1
            while j < n and (stmt[j].isalnum() or stmt[j] == "_"):
                j += 1
            tokens.append(stmt[i:j])
            i = j
            continue
        raise ValueError(f"Unexpected character {c!r} in statement: {stmt!r}")
    return tokens


def _expand_use_tree(
    tokens: list[str], pos: int, prefix: list[str]
) -> tuple[list[str], int]:
    """Recursively flatten a Rust `use` tree into canonical path strings."""
    n = len(tokens)
    segments = list(prefix)
    if pos < n and tokens[pos] == "::":
        pos += 1
    while pos < n:
        tok = tokens[pos]
        if tok == "{":
            pos += 1
            results: list[str] = []
            while pos < n and tokens[pos] != "}":
                sub_paths, pos = _expand_use_tree(tokens, pos, segments)
                results.extend(sub_paths)
                if pos < n and tokens[pos] == ",":
                    pos += 1
                elif pos < n and tokens[pos] == "}":
                    break
                else:
                    got = tokens[pos] if pos < n else "<EOF>"
                    raise ValueError(f"Expected ',' or '}}' in use tree, got {got!r}")
            if pos >= n or tokens[pos] != "}":
                raise ValueError("Unterminated '{' in use tree")
            return results, pos + 1
        if tok == "*":
            path = "::".join(segments + ["*"]) if segments else "*"
            return [path], pos + 1
        if not (tok[0].isalpha() or tok[0] == "_"):
            raise ValueError(f"Expected identifier in use tree, got {tok!r}")
        if tok == "self" and segments:
            pos += 1
        else:
            segments.append(tok)
            pos += 1
        if pos < n and tokens[pos] == "::":
            pos += 1
            continue
        if pos < n and tokens[pos] == "as":
            pos += 1
            if pos >= n:
                raise ValueError("Expected alias identifier after 'as' in use tree")
            alias = tokens[pos]
            pos += 1
            return [f"{'::'.join(segments)} as {alias}"], pos
        return ["::".join(segments)], pos
    raise ValueError("Unexpected end of tokens in use tree")


def _parse_statement(
    stmt: str, cfg_predicate: str | None
) -> list[dict[str, Any]]:
    tokens = _tokenize_statement(stmt)
    if not tokens:
        raise ValueError("Empty top-level statement")
    pos = 0
    if tokens[pos] == "pub":
        pos += 1
        if pos < len(tokens) and tokens[pos] == "(":
            depth = 1
            inner: list[str] = []
            pos += 1
            while pos < len(tokens) and depth > 0:
                if tokens[pos] == "(":
                    depth += 1
                elif tokens[pos] == ")":
                    depth -= 1
                    if depth == 0:
                        pos += 1
                        break
                inner.append(tokens[pos])
                pos += 1
            visibility = f"pub({' '.join(inner)})"
        else:
            visibility = "pub"
    else:
        visibility = "private"

    if pos >= len(tokens):
        raise ValueError(f"Incomplete item after visibility: {stmt!r}")
    kw = tokens[pos]
    pos += 1

    if kw == "mod":
        if pos != len(tokens) - 1:
            raise ValueError(f"Unexpected tokens in mod declaration: {stmt!r}")
        return [
            {
                "item_kind": "mod",
                "visibility": visibility,
                "canonical_path": tokens[pos],
                "cfg_predicate": cfg_predicate,
            }
        ]
    if kw == "use":
        paths, next_pos = _expand_use_tree(tokens, pos, [])
        if next_pos != len(tokens):
            raise ValueError(
                f"Trailing tokens {tokens[next_pos:]!r} in use statement: {stmt!r}"
            )
        item_kind = "pub_use" if visibility == "pub" else "use"
        return [
            {
                "item_kind": item_kind,
                "visibility": visibility,
                "canonical_path": path,
                "cfg_predicate": cfg_predicate,
            }
            for path in paths
        ]
    raise ValueError(f"Unsupported top-level item keyword {kw!r} in lib.rs: {stmt!r}")


def parse_lib_rs_items(source: str) -> list[dict[str, Any]]:
    """Parse `crates/rodas5p-integrators/src/lib.rs` into sorted canonical item dicts."""
    clean = strip_comments(source)
    items: list[dict[str, Any]] = []
    pending_cfgs: list[str] = []
    i = 0
    n = len(clean)

    while i < n:
        while i < n and clean[i].isspace():
            i += 1
        if i >= n:
            break
        if clean[i] == "#":
            j = i + 1
            while j < n and clean[j].isspace():
                j += 1
            if j < n and clean[j] == "!":
                if pending_cfgs:
                    raise ValueError("Inner attribute encountered after outer #[cfg] attribute")
                j += 1
                while j < n and clean[j].isspace():
                    j += 1
                _, i = _read_balanced(clean, j, "[", "]")
                continue
            attr_inner, i = _read_balanced(clean, j, "[", "]")
            cfg_pred = normalize_cfg_attribute(attr_inner)
            if cfg_pred is not None:
                pending_cfgs.append(cfg_pred)
            continue

        # Read statement up to top-level ';' respecting balanced braces/parens/brackets/strings.
        stmt_start = i
        brace_depth = 0
        paren_depth = 0
        bracket_depth = 0
        found_semi = False
        while i < n:
            c = clean[i]
            if c == '"':
                i += 1
                while i < n:
                    if clean[i] == "\\" and i + 1 < n:
                        i += 2
                    elif clean[i] == '"':
                        i += 1
                        break
                    else:
                        i += 1
                continue
            if c == "{":
                brace_depth += 1
            elif c == "}":
                brace_depth -= 1
                if brace_depth < 0:
                    raise ValueError(f"Unmatched '}}' at offset {i}")
            elif c == "(":
                paren_depth += 1
            elif c == ")":
                paren_depth -= 1
                if paren_depth < 0:
                    raise ValueError(f"Unmatched ')' at offset {i}")
            elif c == "[":
                bracket_depth += 1
            elif c == "]":
                bracket_depth -= 1
                if bracket_depth < 0:
                    raise ValueError(f"Unmatched ']' at offset {i}")
            elif c == ";" and brace_depth == 0 and paren_depth == 0 and bracket_depth == 0:
                stmt_text = clean[stmt_start:i]
                i += 1
                found_semi = True
                if not pending_cfgs:
                    cfg_predicate: str | None = None
                elif len(pending_cfgs) == 1:
                    cfg_predicate = pending_cfgs[0]
                else:
                    cfg_predicate = " && ".join(sorted(set(pending_cfgs)))
                pending_cfgs.clear()
                items.extend(_parse_statement(stmt_text, cfg_predicate))
                break
            i += 1
        if not found_semi:
            raise ValueError(
                f"Unterminated top-level statement in lib.rs starting at: {clean[stmt_start:stmt_start+80]!r}"
            )

    if pending_cfgs:
        raise ValueError(f"Dangling outer #[cfg] attribute(s) at EOF: {pending_cfgs}")

    items.sort(
        key=lambda it: (
            it["item_kind"],
            it["canonical_path"],
            it["visibility"],
            it["cfg_predicate"] or "",
        )
    )
    return items


def compute_canonical_items_sha256(items: list[dict[str, Any]]) -> str:
    lines = [
        f"{it['item_kind']}|{it['visibility']}|{it['canonical_path']}|{it['cfg_predicate'] or 'NONE'}\n"
        for it in items
    ]
    return sha256_bytes("".join(lines).encode("utf-8"))


def summarize_items(items: list[dict[str, Any]]) -> dict[str, Any]:
    mods = [it for it in items if it["item_kind"] == "mod"]
    pub_mods = [it for it in mods if it["visibility"] == "pub"]
    private_mods = [it for it in mods if it["visibility"] == "private"]
    pub_uses = [it for it in items if it["item_kind"] == "pub_use"]
    non_pub_uses = [it for it in items if it["item_kind"] == "use"]

    rg_mods = [it for it in mods if it["cfg_predicate"] == RESEARCH_GATES_CFG]
    rg_pub_mods = [it for it in pub_mods if it["cfg_predicate"] == RESEARCH_GATES_CFG]
    rg_private_mods = [it for it in private_mods if it["cfg_predicate"] == RESEARCH_GATES_CFG]
    rg_pub_uses = [it for it in pub_uses if it["cfg_predicate"] == RESEARCH_GATES_CFG]

    cfg_counts: dict[str, int] = {}
    for key, count in sorted(Counter(it["cfg_predicate"] or "UNCONDITIONAL" for it in items).items()):
        cfg_counts[key] = count

    return {
        "total_items": len(items),
        "total_mods": len(mods),
        "pub_mods": len(pub_mods),
        "private_mods": len(private_mods),
        "total_pub_uses": len(pub_uses),
        "non_pub_uses": len(non_pub_uses),
        "research_gates_mods": len(rg_mods),
        "research_gates_pub_mods": len(rg_pub_mods),
        "research_gates_private_mods": len(rg_private_mods),
        "research_gates_pub_uses": len(rg_pub_uses),
        "unconditional_mods": sum(1 for it in mods if it["cfg_predicate"] is None),
        "unconditional_pub_mods": sum(1 for it in pub_mods if it["cfg_predicate"] is None),
        "unconditional_pub_uses": sum(1 for it in pub_uses if it["cfg_predicate"] is None),
        "cfg_predicate_counts": cfg_counts,
    }


def build_manifest(
    source_bytes: bytes, lib_rs_rel_path: str = "crates/rodas5p-integrators/src/lib.rs"
) -> dict[str, Any]:
    source_text = source_bytes.decode("utf-8")
    items = parse_lib_rs_items(source_text)
    return {
        "schema": MANIFEST_SCHEMA,
        "lib_rs_path": lib_rs_rel_path,
        "raw_sha256": sha256_bytes(source_bytes),
        "bytes": len(source_bytes),
        "canonical_items_digest_format": CANONICAL_DIGEST_FORMAT,
        "canonical_items_sha256": compute_canonical_items_sha256(items),
        "summary": summarize_items(items),
        "items": items,
    }


def diff_items(
    expected: list[dict[str, Any]], actual: list[dict[str, Any]]
) -> dict[str, Any]:
    """Compare two canonical sorted item lists and return added/removed/changed details."""
    exp_sorted = sorted(
        expected,
        key=lambda it: (
            it["item_kind"],
            it["canonical_path"],
            it["visibility"],
            it["cfg_predicate"] or "",
        ),
    )
    act_sorted = sorted(
        actual,
        key=lambda it: (
            it["item_kind"],
            it["canonical_path"],
            it["visibility"],
            it["cfg_predicate"] or "",
        ),
    )
    if exp_sorted == act_sorted:
        return {
            "exact_match": True,
            "added": [],
            "removed": [],
            "changed": [],
        }

    def to_tuple(it: dict[str, Any]) -> tuple[str, str, str, str | None]:
        return (
            it["item_kind"],
            it["visibility"],
            it["canonical_path"],
            it["cfg_predicate"],
        )

    exp_counter = Counter(to_tuple(it) for it in exp_sorted)
    act_counter = Counter(to_tuple(it) for it in act_sorted)

    only_exp = list((exp_counter - act_counter).elements())
    only_act = list((act_counter - exp_counter).elements())

    exp_by_key: dict[tuple[str, str], list[tuple[str, str, str, str | None]]] = {}
    for tup in only_exp:
        exp_by_key.setdefault((tup[0], tup[2]), []).append(tup)
    act_by_key: dict[tuple[str, str], list[tuple[str, str, str, str | None]]] = {}
    for tup in only_act:
        act_by_key.setdefault((tup[0], tup[2]), []).append(tup)

    added: list[dict[str, Any]] = []
    removed: list[dict[str, Any]] = []
    changed: list[dict[str, Any]] = []

    def tup_dict(tup: tuple[str, str, str, str | None]) -> dict[str, Any]:
        return {
            "item_kind": tup[0],
            "visibility": tup[1],
            "canonical_path": tup[2],
            "cfg_predicate": tup[3],
        }

    all_keys = sorted(set(exp_by_key) | set(act_by_key))
    for key in all_keys:
        e_list = exp_by_key.get(key, [])
        a_list = act_by_key.get(key, [])
        paired = min(len(e_list), len(a_list))
        for idx in range(paired):
            changed.append(
                {
                    "item_kind": key[0],
                    "canonical_path": key[1],
                    "expected": tup_dict(e_list[idx]),
                    "actual": tup_dict(a_list[idx]),
                }
            )
        for tup in e_list[paired:]:
            removed.append(tup_dict(tup))
        for tup in a_list[paired:]:
            added.append(tup_dict(tup))

    return {
        "exact_match": False,
        "added": added,
        "removed": removed,
        "changed": changed,
    }


def _make_rewrapped_positive_control(source: str) -> str:
    """Create a semantically identical whitespace/comment/attribute-spacing re-wrap."""
    rewrapped = source
    rewrapped = "// Positive-control header comment\n/* Nested /* block */ comment */\n" + rewrapped
    rewrapped = rewrapped.replace(
        '#[cfg(feature = "research-gates")]',
        '#[cfg(  feature =  "research-gates"  )]',
    )
    rewrapped = re.sub(
        r"pub use integrate::\{([^}]+)\};",
        lambda m: "pub use integrate::{\n    "
        + ",\n    ".join(tok.strip() for tok in m.group(1).split(",") if tok.strip())
        + ",\n};",
        rewrapped,
        count=1,
    )
    rewrapped = rewrapped.replace("pub mod mol;", "pub   mod\n    mol ;")
    return rewrapped


def run_self_test(lib_rs_path: Path) -> dict[str, Any]:
    raw_bytes = lib_rs_path.read_bytes()
    source = raw_bytes.decode("utf-8")
    baseline = build_manifest(raw_bytes)
    baseline_items = baseline["items"]
    baseline_digest = baseline["canonical_items_sha256"]

    # Control 1 (Positive): whitespace/newline/comment/formatting re-wrap -> PASS (0 diffs).
    pos_source = _make_rewrapped_positive_control(source)
    pos_bytes = pos_source.encode("utf-8")
    pos_items = parse_lib_rs_items(pos_source)
    pos_digest = compute_canonical_items_sha256(pos_items)
    pos_diff = diff_items(baseline_items, pos_items)
    pos_ok = (
        pos_diff["exact_match"]
        and pos_digest == baseline_digest
        and sha256_bytes(pos_bytes) != baseline["raw_sha256"]
    )

    # Control 2 (Negative 1): deleting a public `pub use` symbol -> FAIL detected.
    target_symbol = "integrate_adaptive,"
    if target_symbol not in source:
        raise ValueError(f"Expected {target_symbol!r} in {lib_rs_path} for negative control 1")
    neg1_source = source.replace(target_symbol, "", 1)
    neg1_items = parse_lib_rs_items(neg1_source)
    neg1_diff = diff_items(baseline_items, neg1_items)
    neg1_ok = (
        not neg1_diff["exact_match"]
        and len(neg1_diff["removed"]) == 1
        and neg1_diff["removed"][0]["item_kind"] == "pub_use"
        and neg1_diff["removed"][0]["canonical_path"] == "integrate::integrate_adaptive"
        and len(neg1_diff["added"]) == 0
        and len(neg1_diff["changed"]) == 0
    )

    # Control 3 (Negative 2): downgrading a `pub mod` to private `mod` -> FAIL detected.
    target_pub_mod = "pub mod mol;"
    if target_pub_mod not in source:
        raise ValueError(f"Expected {target_pub_mod!r} in {lib_rs_path} for negative control 2")
    neg2_source = source.replace(target_pub_mod, "mod mol;", 1)
    neg2_items = parse_lib_rs_items(neg2_source)
    neg2_diff = diff_items(baseline_items, neg2_items)
    neg2_ok = (
        not neg2_diff["exact_match"]
        and len(neg2_diff["changed"]) == 1
        and neg2_diff["changed"][0]["item_kind"] == "mod"
        and neg2_diff["changed"][0]["canonical_path"] == "mol"
        and neg2_diff["changed"][0]["expected"]["visibility"] == "pub"
        and neg2_diff["changed"][0]["actual"]["visibility"] == "private"
    )

    # Control 4 (Negative 3): adding undocumented #[cfg(feature = "research-gates")] to an
    # unconditional `pub mod` -> FAIL detected.
    neg3_source = source.replace(
        target_pub_mod,
        '#[cfg(feature = "research-gates")]\npub mod mol;',
        1,
    )
    neg3_items = parse_lib_rs_items(neg3_source)
    neg3_diff = diff_items(baseline_items, neg3_items)
    neg3_ok = (
        not neg3_diff["exact_match"]
        and len(neg3_diff["changed"]) == 1
        and neg3_diff["changed"][0]["item_kind"] == "mod"
        and neg3_diff["changed"][0]["canonical_path"] == "mol"
        and neg3_diff["changed"][0]["expected"]["cfg_predicate"] is None
        and neg3_diff["changed"][0]["actual"]["cfg_predicate"] == RESEARCH_GATES_CFG
    )

    controls = {
        "positive_whitespace_and_formatting_rewrap": {
            "expected_outcome": "PASS_ZERO_DIFF",
            "passed": pos_ok,
            "raw_sha256_changed": sha256_bytes(pos_bytes) != baseline["raw_sha256"],
            "canonical_items_sha256_matches": pos_digest == baseline_digest,
            "diff": pos_diff,
        },
        "negative_delete_public_pub_use_symbol": {
            "expected_outcome": "FAIL_DETECTED",
            "passed": neg1_ok,
            "mutation": "removed integrate::integrate_adaptive from pub use integrate::{...}",
            "diff": neg1_diff,
        },
        "negative_downgrade_pub_mod_to_private_mod": {
            "expected_outcome": "FAIL_DETECTED",
            "passed": neg2_ok,
            "mutation": "downgraded `pub mod mol;` to `mod mol;`",
            "diff": neg2_diff,
        },
        "negative_add_undocumented_research_gates_cfg": {
            "expected_outcome": "FAIL_DETECTED",
            "passed": neg3_ok,
            "mutation": 'inserted `#[cfg(feature = "research-gates")]` above `pub mod mol;`',
            "diff": neg3_diff,
        },
    }
    all_passed = all(c["passed"] for c in controls.values())
    return {
        "schema": SELF_TEST_SCHEMA,
        "lib_rs_path": str(lib_rs_path),
        "baseline_raw_sha256": baseline["raw_sha256"],
        "baseline_bytes": baseline["bytes"],
        "baseline_canonical_items_sha256": baseline_digest,
        "baseline_summary": baseline["summary"],
        "all_controls_passed": all_passed,
        "controls": controls,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--lib-rs",
        type=Path,
        required=True,
        help="Path to crates/rodas5p-integrators/src/lib.rs",
    )
    mode = ap.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--write",
        type=Path,
        help="Write canonical LIB_RS_SYMBOL_EXPORT_MANIFEST.json to this path",
    )
    mode.add_argument(
        "--verify",
        type=Path,
        help="Verify parsed AST items of --lib-rs against an existing manifest JSON",
    )
    mode.add_argument(
        "--self-test",
        action="store_true",
        help="Run 1 positive and 3 negative in-memory AST controls against --lib-rs",
    )
    ap.add_argument(
        "--output",
        type=Path,
        help="Optional receipt JSON output path (used with --self-test or --verify)",
    )
    args = ap.parse_args(argv)

    if not args.lib_rs.is_file():
        print(f"ERROR: --lib-rs file not found: {args.lib_rs}", file=sys.stderr)
        return 1

    if args.write is not None:
        raw = args.lib_rs.read_bytes()
        manifest = build_manifest(raw)
        args.write.parent.mkdir(parents=True, exist_ok=True)
        args.write.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
        print(
            json.dumps(
                {
                    "action": "write",
                    "manifest_path": str(args.write),
                    "raw_sha256": manifest["raw_sha256"],
                    "bytes": manifest["bytes"],
                    "canonical_items_sha256": manifest["canonical_items_sha256"],
                    "summary": manifest["summary"],
                },
                indent=2,
            )
        )
        return 0

    if args.verify is not None:
        if not args.verify.is_file():
            print(f"ERROR: --verify manifest not found: {args.verify}", file=sys.stderr)
            return 1
        expected_doc = json.loads(args.verify.read_text(encoding="utf-8"))
        actual_raw = args.lib_rs.read_bytes()
        actual_doc = build_manifest(actual_raw)
        diff = diff_items(expected_doc["items"], actual_doc["items"])
        digest_match = (
            expected_doc.get("canonical_items_sha256")
            == actual_doc["canonical_items_sha256"]
        )
        summary_match = expected_doc.get("summary") == actual_doc["summary"]
        ok = diff["exact_match"] and digest_match and summary_match
        result = {
            "schema": VERIFY_SCHEMA,
            "lib_rs_path": str(args.lib_rs),
            "manifest_path": str(args.verify),
            "ast_match": ok,
            "raw_sha256_matches": expected_doc.get("raw_sha256")
            == actual_doc["raw_sha256"],
            "expected_canonical_items_sha256": expected_doc.get("canonical_items_sha256"),
            "actual_canonical_items_sha256": actual_doc["canonical_items_sha256"],
            "expected_summary": expected_doc.get("summary"),
            "actual_summary": actual_doc["summary"],
            "diff": diff,
        }
        text = json.dumps(result, indent=2) + "\n"
        if args.output is not None:
            args.output.parent.mkdir(parents=True, exist_ok=True)
            args.output.write_text(text, encoding="utf-8")
        print(text, end="")
        return 0 if ok else 1

    # --self-test
    receipt = run_self_test(args.lib_rs)
    text = json.dumps(receipt, indent=2) + "\n"
    if args.output is not None:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text, encoding="utf-8")
    print(text, end="")
    return 0 if receipt["all_controls_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
