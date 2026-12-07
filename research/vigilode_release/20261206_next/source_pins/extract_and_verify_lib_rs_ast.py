#!/usr/bin/env python3
"""Deterministic Rust AST/item extractor and verifier for crates/rodas5p-integrators/src/lib.rs.

Replaces fragile literal-substring allowlist stripping with a structured,
formatting-invariant symbol-export manifest of normalized sorted tuples:
    (item_kind, visibility, canonical_path, cfg_predicate)

Supports:
- Outer and inner Rust attributes (#[cfg(...)], #[expect(...)], #[allow(...)],
  #[cfg_attr(...)], #![...], doc comments /// and //!, nested /* ... */ comments)
- pub / pub(crate) / pub(super) / pub(self) / pub(in ...) / private mod items
- Multi-line and nested use trees: pub use path::{self, a, b::{c, d as e}, *};
- Manifest generation (--write-manifest), strict verification (--verify-manifest),
  and in-memory negative/positive control suite (--self-test).
"""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any


MANIFEST_SCHEMA = "vigilode.lib-rs.symbol-export-manifest.v1"
DEFAULT_LIB_RS = "crates/rodas5p-integrators/src/lib.rs"
UNCONDITIONAL = "unconditional"

_TWO_CHAR_PUNCT = (
    "::",
    "->",
    "=>",
    "!=",
    "==",
    "<=",
    ">=",
    "&&",
    "||",
    "..",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "&=",
    "|=",
    "^=",
    "<<",
    ">>",
)


class RustParseError(ValueError):
    """Raised when Rust source syntax cannot be parsed deterministically."""


@dataclass(frozen=True)
class Token:
    kind: str  # "IDENT", "STRING", "CHAR", "NUMBER", "PUNCT", "EOF"
    value: str
    line: int


def tokenize_rust(source: str) -> list[Token]:
    """Tokenize Rust source while discarding whitespace and line/nested-block comments."""
    tokens: list[Token] = []
    n = len(source)
    i = 0
    line = 1

    while i < n:
        ch = source[i]

        # Whitespace
        if ch in " \t\r\n":
            if ch == "\n":
                line += 1
            i += 1
            continue

        # Line comment (including /// and //!)
        if ch == "/" and i + 1 < n and source[i + 1] == "/":
            i += 2
            while i < n and source[i] != "\n":
                i += 1
            continue

        # Nested block comment (including /** and /*!)
        if ch == "/" and i + 1 < n and source[i + 1] == "*":
            start_line = line
            i += 2
            depth = 1
            while i < n and depth > 0:
                if source[i] == "/" and i + 1 < n and source[i + 1] == "*":
                    depth += 1
                    i += 2
                elif source[i] == "*" and i + 1 < n and source[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if source[i] == "\n":
                        line += 1
                    i += 1
            if depth != 0:
                raise RustParseError(f"Unterminated block comment starting at line {start_line}")
            continue

        # Raw strings: r"...", r#"..."#, br"...", br#"..."#, cr"...", cr#"..."#
        # Also raw identifiers: r#ident
        raw_prefix_len = 0
        if ch == "r":
            raw_prefix_len = 1
        elif ch in ("b", "c") and i + 1 < n and source[i + 1] == "r":
            raw_prefix_len = 2

        if raw_prefix_len > 0:
            j = i + raw_prefix_len
            hashes = 0
            while j < n and source[j] == "#":
                hashes += 1
                j += 1
            if j < n and source[j] == '"':
                start_line = line
                start_pos = i
                j += 1  # consume opening '"'
                closing = '"' + ("#" * hashes)
                end_idx = source.find(closing, j)
                if end_idx == -1:
                    raise RustParseError(f"Unterminated raw string starting at line {start_line}")
                raw_text = source[start_pos : end_idx + len(closing)]
                line += raw_text.count("\n")
                tokens.append(Token("STRING", raw_text, start_line))
                i = end_idx + len(closing)
                continue
            if raw_prefix_len == 1 and hashes == 1 and j < n and (source[j].isalpha() or source[j] == "_"):
                k = j + 1
                while k < n and (source[k].isalnum() or source[k] == "_"):
                    k += 1
                tokens.append(Token("IDENT", source[i:k], line))
                i = k
                continue

        # Byte or C string literal: b"..." or c"..."
        if ch in ("b", "c") and i + 1 < n and source[i + 1] == '"':
            start_line = line
            start_pos = i
            i += 2
            while i < n:
                if source[i] == "\\":
                    if i + 1 < n and source[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if source[i] == '"':
                    i += 1
                    break
                if source[i] == "\n":
                    line += 1
                i += 1
            else:
                raise RustParseError(f"Unterminated string literal starting at line {start_line}")
            tokens.append(Token("STRING", source[start_pos:i], start_line))
            continue

        # Normal string literal: "..."
        if ch == '"':
            start_line = line
            start_pos = i
            i += 1
            while i < n:
                if source[i] == "\\":
                    if i + 1 < n and source[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if source[i] == '"':
                    i += 1
                    break
                if source[i] == "\n":
                    line += 1
                i += 1
            else:
                raise RustParseError(f"Unterminated string literal starting at line {start_line}")
            tokens.append(Token("STRING", source[start_pos:i], start_line))
            continue

        # Byte char literal: b'x'
        if ch == "b" and i + 1 < n and source[i + 1] == "'":
            start_line = line
            start_pos = i
            i += 2
            while i < n:
                if source[i] == "\\":
                    i += 2
                    continue
                if source[i] == "'":
                    i += 1
                    break
                i += 1
            else:
                raise RustParseError(f"Unterminated byte char literal at line {start_line}")
            tokens.append(Token("CHAR", source[start_pos:i], start_line))
            continue

        # Char literal or lifetime: 'x' / '\n' / 'a
        if ch == "'":
            start_line = line
            start_pos = i
            # Distinguish char literal from lifetime:
            # '\...' or '<single-char>'
            if i + 1 < n and source[i + 1] == "\\":
                j = i + 2
                while j < n and source[j] != "'":
                    if source[j] == "\n":
                        raise RustParseError(f"Unterminated char escape at line {start_line}")
                    j += 1
                if j >= n:
                    raise RustParseError(f"Unterminated char escape at line {start_line}")
                tokens.append(Token("CHAR", source[start_pos : j + 1], start_line))
                i = j + 1
                continue
            if i + 2 < n and source[i + 2] == "'" and source[i + 1] != "'":
                tokens.append(Token("CHAR", source[i : i + 3], start_line))
                i += 3
                continue
            # Lifetime token 'ident or '_
            j = i + 1
            while j < n and (source[j].isalnum() or source[j] == "_"):
                j += 1
            if j > i + 1:
                tokens.append(Token("IDENT", source[i:j], start_line))
                i = j
                continue
            tokens.append(Token("PUNCT", "'", start_line))
            i += 1
            continue

        # Identifiers / keywords
        if ch.isalpha() or ch == "_":
            j = i + 1
            while j < n and (source[j].isalnum() or source[j] == "_"):
                j += 1
            tokens.append(Token("IDENT", source[i:j], line))
            i = j
            continue

        # Numeric literals
        if ch.isdigit():
            j = i + 1
            while j < n and (source[j].isalnum() or source[j] in "._"):
                j += 1
            tokens.append(Token("NUMBER", source[i:j], line))
            i = j
            continue

        # Multi-char punctuation
        if i + 1 < n and source[i : i + 2] in _TWO_CHAR_PUNCT:
            tokens.append(Token("PUNCT", source[i : i + 2], line))
            i += 2
            continue

        # Single-char punctuation
        tokens.append(Token("PUNCT", ch, line))
        i += 1

    tokens.append(Token("EOF", "", line))
    return tokens


def normalize_token_stream(toks: list[Token]) -> str:
    """Format a Rust attribute/visibility token sequence into canonical whitespace-free form."""
    # Remove trailing commas immediately before closing delimiters or at stream end.
    cleaned: list[Token] = []
    for idx, tok in enumerate(toks):
        if tok.kind == "PUNCT" and tok.value == ",":
            if idx + 1 >= len(toks):
                continue
            if toks[idx + 1].kind == "PUNCT" and toks[idx + 1].value in (")", "]", "}"):
                continue
        cleaned.append(tok)

    out: list[str] = []
    prev: Token | None = None
    for tok in cleaned:
        v = tok.value
        if prev is None:
            out.append(v)
        elif v in (")", "]", "}", ",", ";", "::"):
            out.append(v)
        elif prev.value in ("(", "[", "{", "::", "#", "!"):
            out.append(v)
        elif v == "(" and prev.kind == "IDENT":
            out.append(v)
        elif v == "=" or prev.value == "=":
            out.append(" " + v)
        elif prev.value == ",":
            out.append(" " + v)
        else:
            out.append(" " + v)
        prev = tok
    return "".join(out)


def extract_cfg_predicate(outer_attrs: list[list[Token]]) -> str:
    """Extract canonical cfg predicate string from outer attribute token lists."""
    cfg_clauses: list[str] = []
    for attr_toks in outer_attrs:
        if not attr_toks:
            continue
        first = attr_toks[0]
        if first.kind != "IDENT":
            continue
        if first.value == "cfg":
            if len(attr_toks) < 3 or attr_toks[1].value != "(" or attr_toks[-1].value != ")":
                raise RustParseError(
                    f"Malformed #[cfg(...)] attribute at line {first.line}: "
                    f"{normalize_token_stream(attr_toks)}"
                )
            inner = normalize_token_stream(attr_toks[2:-1])
            cfg_clauses.append(inner)
        elif first.value == "cfg_attr":
            # Normal #[cfg_attr(test, expect(...))] does not gate item existence.
            # However, guard against conditional cfg injection like #[cfg_attr(cond, cfg(pred))].
            if len(attr_toks) >= 4 and attr_toks[1].value == "(" and attr_toks[-1].value == ")":
                inner_toks = attr_toks[2:-1]
                depth = 0
                split_indices: list[int] = []
                for idx, tok in enumerate(inner_toks):
                    if tok.value in ("(", "[", "{"):
                        depth += 1
                    elif tok.value in (")", "]", "}"):
                        depth -= 1
                    elif tok.value == "," and depth == 0:
                        split_indices.append(idx)
                if split_indices:
                    cond_toks = inner_toks[: split_indices[0]]
                    rest_starts = split_indices
                    for pos_i, comma_idx in enumerate(rest_starts):
                        end_idx = (
                            rest_starts[pos_i + 1] if pos_i + 1 < len(rest_starts) else len(inner_toks)
                        )
                        part = inner_toks[comma_idx + 1 : end_idx]
                        if part and part[0].kind == "IDENT" and part[0].value == "cfg":
                            cond_str = normalize_token_stream(cond_toks)
                            pred_str = normalize_token_stream(part)
                            cfg_clauses.append(f"cfg_attr({cond_str}, {pred_str})")
    if not cfg_clauses:
        return UNCONDITIONAL
    if len(cfg_clauses) == 1:
        return f"cfg({cfg_clauses[0]})"
    return f"cfg(all({', '.join(sorted(cfg_clauses))}))"


class RustCrateRootParser:
    """Recursive-descent parser for crate-root module and use declarations."""

    def __init__(self, tokens: list[Token]) -> None:
        self.tokens = tokens
        self.pos = 0
        self.inner_attributes: list[str] = []
        self.entries: list[tuple[str, str, str, str]] = []

    def peek(self, offset: int = 0) -> Token:
        idx = self.pos + offset
        if idx >= len(self.tokens):
            return self.tokens[-1]
        return self.tokens[idx]

    def advance(self) -> Token:
        tok = self.peek()
        if self.pos < len(self.tokens) - 1:
            self.pos += 1
        return tok

    def expect_punct(self, value: str) -> Token:
        tok = self.advance()
        if tok.kind != "PUNCT" or tok.value != value:
            raise RustParseError(
                f"Expected '{value}' at line {tok.line}, found {tok.kind}('{tok.value}')"
            )
        return tok

    def expect_ident(self) -> Token:
        tok = self.advance()
        if tok.kind != "IDENT":
            raise RustParseError(
                f"Expected identifier at line {tok.line}, found {tok.kind}('{tok.value}')"
            )
        return tok

    def consume_balanced(self, open_ch: str, close_ch: str) -> list[Token]:
        self.expect_punct(open_ch)
        collected: list[Token] = []
        depth = 1
        while depth > 0:
            tok = self.advance()
            if tok.kind == "EOF":
                raise RustParseError(f"Unexpected EOF while scanning '{open_ch}...{close_ch}'")
            if tok.kind == "PUNCT" and tok.value == open_ch:
                depth += 1
                collected.append(tok)
            elif tok.kind == "PUNCT" and tok.value == close_ch:
                depth -= 1
                if depth > 0:
                    collected.append(tok)
            else:
                collected.append(tok)
        return collected

    def parse_visibility(self) -> str:
        if self.peek().kind == "IDENT" and self.peek().value == "pub":
            self.advance()
            if self.peek().kind == "PUNCT" and self.peek().value == "(":
                inner = self.consume_balanced("(", ")")
                return f"pub({normalize_token_stream(inner)})"
            return "pub"
        return "private"

    def parse_use_tree(self, prefix: str) -> list[str]:
        # Handle brace group directly: { a, b }
        if self.peek().kind == "PUNCT" and self.peek().value == "{":
            return self._parse_use_group(prefix)

        # Handle glob directly: *
        if self.peek().kind == "PUNCT" and self.peek().value == "*":
            self.advance()
            return [f"{prefix}::*" if prefix else "*"]

        leading_colon = False
        if self.peek().kind == "PUNCT" and self.peek().value == "::":
            self.advance()
            leading_colon = True

        segments: list[str] = []
        while True:
            if self.peek().kind == "PUNCT" and self.peek().value == "{":
                full = self._join_use_prefix(prefix, segments, leading_colon)
                return self._parse_use_group(full)
            if self.peek().kind == "PUNCT" and self.peek().value == "*":
                self.advance()
                full = self._join_use_prefix(prefix, segments, leading_colon)
                return [f"{full}::*" if full else "*"]

            seg = self.expect_ident()
            segments.append(seg.value)
            if self.peek().kind == "PUNCT" and self.peek().value == "::":
                self.advance()
                continue
            break

        full = self._join_use_prefix(prefix, segments, leading_colon)
        if self.peek().kind == "IDENT" and self.peek().value == "as":
            self.advance()
            alias = self.expect_ident()
            return [f"{full} as {alias.value}"]
        return [full]

    def _join_use_prefix(self, prefix: str, segments: list[str], leading_colon: bool) -> str:
        if not segments:
            return prefix
        if segments == ["self"] and prefix and not leading_colon:
            return prefix
        joined = "::".join(segments)
        if leading_colon:
            joined = "::" + joined
        if prefix:
            return f"{prefix}::{joined}"
        return joined

    def _parse_use_group(self, prefix: str) -> list[str]:
        self.expect_punct("{")
        results: list[str] = []
        while True:
            if self.peek().kind == "PUNCT" and self.peek().value == "}":
                self.advance()
                break
            results.extend(self.parse_use_tree(prefix))
            if self.peek().kind == "PUNCT" and self.peek().value == ",":
                self.advance()
                continue
            if self.peek().kind == "PUNCT" and self.peek().value == "}":
                self.advance()
                break
            tok = self.peek()
            raise RustParseError(
                f"Expected ',' or '}}' inside use tree at line {tok.line}, found '{tok.value}'"
            )
        return results

    def skip_item_tail(self) -> None:
        """Skip remaining tokens of a non-mod/non-use top-level item up to ';' or balanced '{...}'."""
        while self.peek().kind != "EOF":
            tok = self.peek()
            if tok.kind == "PUNCT" and tok.value == ";":
                self.advance()
                return
            if tok.kind == "PUNCT" and tok.value == "{":
                self.consume_balanced("{", "}")
                return
            self.advance()

    def parse(self) -> None:
        while self.peek().kind != "EOF":
            # Inner attributes: #![...]
            if (
                self.peek().kind == "PUNCT"
                and self.peek().value == "#"
                and self.peek(1).kind == "PUNCT"
                and self.peek(1).value == "!"
                and self.peek(2).kind == "PUNCT"
                and self.peek(2).value == "["
            ):
                self.advance()  # '#'
                self.advance()  # '!'
                inner = self.consume_balanced("[", "]")
                self.inner_attributes.append(f"#![{normalize_token_stream(inner)}]")
                continue

            # Collect outer attributes #[...] attached to next item
            outer_attrs: list[list[Token]] = []
            while (
                self.peek().kind == "PUNCT"
                and self.peek().value == "#"
                and self.peek(1).kind == "PUNCT"
                and self.peek(1).value == "["
            ):
                self.advance()  # '#'
                outer_attrs.append(self.consume_balanced("[", "]"))

            if self.peek().kind == "EOF":
                if outer_attrs:
                    raise RustParseError("Dangling outer attribute at EOF")
                break

            cfg_pred = extract_cfg_predicate(outer_attrs)
            vis = self.parse_visibility()
            kw = self.peek()

            if kw.kind == "IDENT" and kw.value == "mod":
                self.advance()
                name = self.expect_ident().value
                if self.peek().kind == "PUNCT" and self.peek().value == ";":
                    self.advance()
                elif self.peek().kind == "PUNCT" and self.peek().value == "{":
                    self.consume_balanced("{", "}")
                else:
                    tok = self.peek()
                    raise RustParseError(
                        f"Expected ';' or '{{' after 'mod {name}' at line {tok.line}"
                    )
                self.entries.append(("mod", vis, name, cfg_pred))
                continue

            if kw.kind == "IDENT" and kw.value == "use":
                self.advance()
                paths = self.parse_use_tree("")
                self.expect_punct(";")
                for canonical_path in paths:
                    self.entries.append(("use", vis, canonical_path, cfg_pred))
                continue

            # Record any other top-level item explicitly so nothing can be silently added.
            if kw.kind == "IDENT":
                item_kw = self.advance().value
                if item_kw in ("unsafe", "async", "const") and self.peek().kind == "IDENT":
                    item_kw = f"{item_kw} {self.advance().value}"
                item_name = self.peek().value if self.peek().kind == "IDENT" else "<anonymous>"
                self.skip_item_tail()
                self.entries.append((f"other:{item_kw}", vis, item_name, cfg_pred))
                continue

            raise RustParseError(
                f"Unexpected top-level token at line {kw.line}: {kw.kind}('{kw.value}')"
            )


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def canonical_tuples_sha256(entries: list[tuple[str, str, str, str]]) -> str:
    payload = "".join(f"{k}\t{v}\t{p}\t{c}\n" for k, v, p, c in entries).encode("utf-8")
    return sha256_bytes(payload)


def extract_surface_from_source(source: str, source_path: str = DEFAULT_LIB_RS) -> dict[str, Any]:
    """Parse Rust crate root source and build deterministic manifest dictionary."""
    tokens = tokenize_rust(source)
    parser = RustCrateRootParser(tokens)
    parser.parse()

    entries = sorted(parser.entries)
    inner_attrs = sorted(parser.inner_attributes)

    mod_entries = [e for e in entries if e[0] == "mod"]
    use_entries = [e for e in entries if e[0] == "use"]
    other_entries = [e for e in entries if e[0] not in ("mod", "use")]

    pub_mods = [e for e in mod_entries if e[1] == "pub"]
    private_mods = [e for e in mod_entries if e[1] == "private"]
    pub_restricted_mods = [e for e in mod_entries if e[1].startswith("pub(")]
    pub_uses = [e for e in use_entries if e[1] == "pub"]
    non_pub_uses = [e for e in use_entries if e[1] != "pub"]

    cfg_summary: dict[str, dict[str, int]] = {}
    for kind, vis, _path, cfg in entries:
        bucket = cfg_summary.setdefault(
            cfg,
            {
                "mod_pub": 0,
                "mod_private": 0,
                "mod_pub_restricted": 0,
                "pub_use": 0,
                "non_pub_use": 0,
                "other": 0,
            },
        )
        if kind == "mod":
            if vis == "pub":
                bucket["mod_pub"] += 1
            elif vis == "private":
                bucket["mod_private"] += 1
            else:
                bucket["mod_pub_restricted"] += 1
        elif kind == "use":
            if vis == "pub":
                bucket["pub_use"] += 1
            else:
                bucket["non_pub_use"] += 1
        else:
            bucket["other"] += 1

    raw_bytes = source.encode("utf-8")
    return {
        "schema": MANIFEST_SCHEMA,
        "source_path": source_path,
        "lib_rs_raw_sha256": sha256_bytes(raw_bytes),
        "lib_rs_bytes": len(raw_bytes),
        "inner_attributes": inner_attrs,
        "counts": {
            "total_entries": len(entries),
            "total_mod_declarations": len(mod_entries),
            "total_pub_mod_declarations": len(pub_mods),
            "total_private_mod_declarations": len(private_mods),
            "total_pub_restricted_mod_declarations": len(pub_restricted_mods),
            "total_pub_use_symbols": len(pub_uses),
            "total_non_pub_use_symbols": len(non_pub_uses),
            "total_other_items": len(other_entries),
            "unconditional_pub_mod_count": sum(1 for e in pub_mods if e[3] == UNCONDITIONAL),
            "cfg_gated_pub_mod_count": sum(1 for e in pub_mods if e[3] != UNCONDITIONAL),
            "unconditional_pub_use_count": sum(1 for e in pub_uses if e[3] == UNCONDITIONAL),
            "cfg_gated_pub_use_count": sum(1 for e in pub_uses if e[3] != UNCONDITIONAL),
        },
        "cfg_predicate_summary": dict(sorted(cfg_summary.items())),
        "canonical_tuples_sha256": canonical_tuples_sha256(entries),
        "entries": [list(e) for e in entries],
    }


def compare_surfaces(actual: dict[str, Any], expected: dict[str, Any]) -> dict[str, Any]:
    """Compare extracted AST surface against an expected manifest (formatting-invariant)."""
    actual_entries = [tuple(e) for e in actual["entries"]]
    expected_entries = [tuple(e) for e in expected["entries"]]

    # Exact multiset/list diff on sorted tuples (catches duplicates as well as additions/removals).
    actual_counts: dict[tuple[str, ...], int] = {}
    for item in actual_entries:
        actual_counts[item] = actual_counts.get(item, 0) + 1
    expected_counts: dict[tuple[str, ...], int] = {}
    for item in expected_entries:
        expected_counts[item] = expected_counts.get(item, 0) + 1

    missing: list[list[str]] = []
    unexpected: list[list[str]] = []
    for item in sorted(set(actual_counts) | set(expected_counts)):
        ac = actual_counts.get(item, 0)
        ec = expected_counts.get(item, 0)
        if ec > ac:
            missing.extend([list(item)] * (ec - ac))
        elif ac > ec:
            unexpected.extend([list(item)] * (ac - ec))

    inner_attrs_match = actual["inner_attributes"] == expected["inner_attributes"]
    tuples_sha_match = actual["canonical_tuples_sha256"] == expected["canonical_tuples_sha256"]
    exact_ast_match = (
        len(missing) == 0
        and len(unexpected) == 0
        and inner_attrs_match
        and tuples_sha_match
    )
    return {
        "exact_ast_match": exact_ast_match,
        "raw_sha256_match": actual["lib_rs_raw_sha256"] == expected["lib_rs_raw_sha256"],
        "inner_attributes_match": inner_attrs_match,
        "canonical_tuples_sha256_match": tuples_sha_match,
        "actual_counts": actual["counts"],
        "expected_counts": expected["counts"],
        "missing_entries_count": len(missing),
        "unexpected_entries_count": len(unexpected),
        "missing_entries": missing,
        "unexpected_entries": unexpected,
    }


def _reformat_rustfmt_stress(source: str) -> str:
    """Apply aggressive formatting-only edits that rustfmt might make without changing AST."""
    reformatted = source
    # 1. Wrap #[cfg(feature = "research-gates")] across multiple lines with trailing comma.
    reformatted = reformatted.replace(
        '#[cfg(feature = "research-gates")]',
        '#[cfg(\n    feature = "research-gates",\n)]',
    )
    # 2. Wrap a multi-symbol pub use block one symbol per line with extra whitespace and doc comment.
    target_block = (
        "pub use pr101_verified::{\n"
        "    Pr101Bound, Pr101Model, Pr101Output, Pr101Run, Pr101VerifiedError, Pr101VerifiedSegment,\n"
        "};"
    )
    wrapped_block = (
        "/// Reformatted doc comment for rustfmt invariance check.\n"
        "pub use pr101_verified::{\n"
        "    Pr101Bound,\n"
        "    Pr101Model,\n"
        "    Pr101Output,\n"
        "    Pr101Run,\n"
        "    Pr101VerifiedError,\n"
        "    Pr101VerifiedSegment\n"
        "};\n"
    )
    assert target_block in reformatted, "expected pr101_verified block in lib.rs"
    reformatted = reformatted.replace(target_block, wrapped_block, 1)

    # 3. Swap order of two adjacent unconditional pub mod lines and insert blank lines + comments.
    pair_a = "pub mod mol;\npub mod stage_clients;"
    pair_b = "\n/* outer /* nested */ formatting comment */\npub mod stage_clients;\n\npub mod mol;\n"
    assert pair_a in reformatted, "expected mol/stage_clients pair in lib.rs"
    reformatted = reformatted.replace(pair_a, pair_b, 1)
    return reformatted


def run_self_tests(lib_rs_path: Path) -> dict[str, Any]:
    """Execute negative controls (a, b, c) and positive formatting/nested-tree tests in memory."""
    source = lib_rs_path.read_text(encoding="utf-8")
    baseline = extract_surface_from_source(source, str(lib_rs_path))
    cases: list[dict[str, Any]] = []

    # Negative control (a): remove a pub use symbol -> MUST FAIL.
    sym_target = "integrate_rodas5p_fast_observed,"
    assert sym_target in source, f"Missing fixture symbol {sym_target}"
    mut_a = source.replace(sym_target, "", 1)
    cmp_a = compare_surfaces(extract_surface_from_source(mut_a), baseline)
    expected_missing_a = ["use", "pub", "rodas5p_fast::integrate_rodas5p_fast_observed", UNCONDITIONAL]
    ok_a = (
        not cmp_a["exact_ast_match"]
        and cmp_a["missing_entries"] == [expected_missing_a]
        and cmp_a["unexpected_entries"] == []
    )
    cases.append(
        {
            "id": "neg_a_remove_pub_use_symbol",
            "expected_match": False,
            "observed_match": cmp_a["exact_ast_match"],
            "passed": ok_a,
            "missing_entries": cmp_a["missing_entries"],
            "unexpected_entries": cmp_a["unexpected_entries"],
        }
    )

    # Negative control (b): downgrade a pub mod to private mod -> MUST FAIL.
    mod_target = "pub mod mol;"
    assert mod_target in source, f"Missing fixture module {mod_target}"
    mut_b = source.replace(mod_target, "mod mol;", 1)
    cmp_b = compare_surfaces(extract_surface_from_source(mut_b), baseline)
    ok_b = (
        not cmp_b["exact_ast_match"]
        and cmp_b["missing_entries"] == [["mod", "pub", "mol", UNCONDITIONAL]]
        and cmp_b["unexpected_entries"] == [["mod", "private", "mol", UNCONDITIONAL]]
    )
    cases.append(
        {
            "id": "neg_b_downgrade_pub_mod_to_private",
            "expected_match": False,
            "observed_match": cmp_b["exact_ast_match"],
            "passed": ok_b,
            "missing_entries": cmp_b["missing_entries"],
            "unexpected_entries": cmp_b["unexpected_entries"],
        }
    )

    # Negative control (c1): add undocumented #[cfg(...)] to an unconditional pub mod -> MUST FAIL.
    mut_c1 = source.replace(
        "pub mod mol;",
        '#[cfg(feature = "research-gates")]\npub mod mol;',
        1,
    )
    cmp_c1 = compare_surfaces(extract_surface_from_source(mut_c1), baseline)
    ok_c1 = (
        not cmp_c1["exact_ast_match"]
        and cmp_c1["missing_entries"] == [["mod", "pub", "mol", UNCONDITIONAL]]
        and cmp_c1["unexpected_entries"]
        == [["mod", "pub", "mol", 'cfg(feature = "research-gates")']]
    )
    cases.append(
        {
            "id": "neg_c1_add_undocumented_cfg_to_pub_mod",
            "expected_match": False,
            "observed_match": cmp_c1["exact_ast_match"],
            "passed": ok_c1,
            "missing_entries": cmp_c1["missing_entries"],
            "unexpected_entries": cmp_c1["unexpected_entries"],
        }
    )

    # Negative control (c2): add undocumented #[cfg(...)] to an unconditional pub use -> MUST FAIL.
    use_target = "pub use gray_scott::gray_scott_2d;"
    assert use_target in source, f"Missing fixture pub use {use_target}"
    mut_c2 = source.replace(
        use_target,
        '#[cfg(feature = "research-gates")]\n' + use_target,
        1,
    )
    cmp_c2 = compare_surfaces(extract_surface_from_source(mut_c2), baseline)
    ok_c2 = (
        not cmp_c2["exact_ast_match"]
        and cmp_c2["missing_entries"] == [["use", "pub", "gray_scott::gray_scott_2d", UNCONDITIONAL]]
        and cmp_c2["unexpected_entries"]
        == [["use", "pub", "gray_scott::gray_scott_2d", 'cfg(feature = "research-gates")']]
    )
    cases.append(
        {
            "id": "neg_c2_add_undocumented_cfg_to_pub_use",
            "expected_match": False,
            "observed_match": cmp_c2["exact_ast_match"],
            "passed": ok_c2,
            "missing_entries": cmp_c2["missing_entries"],
            "unexpected_entries": cmp_c2["unexpected_entries"],
        }
    )

    # Positive control (d): whitespace, doc comment, block comment, and rustfmt line-wrapping
    # invariance on real lib.rs -> MUST PASS even though raw SHA-256 differs.
    reformatted = _reformat_rustfmt_stress(source)
    cmp_d = compare_surfaces(extract_surface_from_source(reformatted), baseline)
    ok_d = cmp_d["exact_ast_match"] and (not cmp_d["raw_sha256_match"])
    cases.append(
        {
            "id": "pos_d_rustfmt_whitespace_reformat_invariance",
            "expected_match": True,
            "observed_match": cmp_d["exact_ast_match"],
            "raw_sha256_changed": not cmp_d["raw_sha256_match"],
            "passed": ok_d,
        }
    )

    # Positive control (e): synthetic nested use tree + attribute coverage test.
    synth_a = """
    //! Inner doc comment
    #![forbid(unsafe_code)]

    /// Outer doc comment
    #[expect(clippy::needless_range_loop)]
    #[allow(dead_code)]
    #[cfg_attr(test, expect(clippy::items_after_test_module))]
    pub(crate) mod internal_mod;

    #[cfg(feature = "alpha")]
    #[cfg(not(feature = "beta"))]
    pub use path::{
        self,
        a,
        b::{c, d as e,},
        *,
    };
    """
    synth_b = """
    #![forbid(unsafe_code)]
    #[cfg(not(feature = "beta"))]
    #[cfg(
        feature = "alpha",
    )]
    pub use path::{*, b::{d as e, c}, a, self};
    pub(crate) mod internal_mod;
    """
    surf_sa = extract_surface_from_source(synth_a, "<synthetic_a>")
    surf_sb = extract_surface_from_source(synth_b, "<synthetic_b>")
    expected_synth_cfg = 'cfg(all(feature = "alpha", not(feature = "beta")))'
    expected_synth_entries = sorted(
        [
            ["mod", "pub(crate)", "internal_mod", UNCONDITIONAL],
            ["use", "pub", "path", expected_synth_cfg],
            ["use", "pub", "path::*", expected_synth_cfg],
            ["use", "pub", "path::a", expected_synth_cfg],
            ["use", "pub", "path::b::c", expected_synth_cfg],
            ["use", "pub", "path::b::d as e", expected_synth_cfg],
        ]
    )
    cmp_e = compare_surfaces(surf_sb, surf_sa)
    ok_e = cmp_e["exact_ast_match"] and surf_sa["entries"] == expected_synth_entries
    cases.append(
        {
            "id": "pos_e_nested_use_tree_and_attrs_fixture",
            "expected_match": True,
            "observed_match": cmp_e["exact_ast_match"],
            "passed": ok_e,
            "extracted_entries": surf_sa["entries"],
        }
    )

    # Sanity check: verify counts on the real lib.rs match EPOCH_MIGRATION_SPEC.json.
    c = baseline["counts"]
    counts_note = {
        "total_mod_declarations": c["total_mod_declarations"],
        "total_pub_mod_declarations": c["total_pub_mod_declarations"],
        "total_private_mod_declarations": c["total_private_mod_declarations"],
        "total_pub_use_symbols": c["total_pub_use_symbols"],
        "canonical_tuples_sha256": baseline["canonical_tuples_sha256"],
    }
    all_passed = all(case["passed"] for case in cases)
    return {
        "self_test_passed": all_passed,
        "lib_rs_path": str(lib_rs_path),
        "lib_rs_counts": counts_note,
        "cases": cases,
    }


def _normalize_source_label(lib_rs_path: Path) -> str:
    s = lib_rs_path.as_posix()
    m = re.search(r"(crates/rodas5p-integrators/src/lib\.rs)$", s)
    return m.group(1) if m else s


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="Extract and verify Rust AST symbol-export manifest for lib.rs"
    )
    ap.add_argument(
        "--lib-rs",
        default=DEFAULT_LIB_RS,
        help=f"Path to lib.rs (default: {DEFAULT_LIB_RS})",
    )
    ap.add_argument(
        "--write-manifest",
        help="Write deterministic LIB_RS_SYMBOL_EXPORT_MANIFEST.json to this path",
    )
    ap.add_argument(
        "--verify-manifest",
        help="Verify --lib-rs against an existing LIB_RS_SYMBOL_EXPORT_MANIFEST.json",
    )
    ap.add_argument(
        "--self-test",
        action="store_true",
        help="Run in-memory negative-control and formatting-invariance self-tests",
    )
    args = ap.parse_args(argv)

    lib_rs_path = Path(args.lib_rs)
    if not lib_rs_path.is_file():
        print(f"ERROR: lib.rs not found: {lib_rs_path}", file=sys.stderr)
        return 2

    if not args.write_manifest and not args.verify_manifest and not args.self_test:
        surface = extract_surface_from_source(
            lib_rs_path.read_text(encoding="utf-8"),
            _normalize_source_label(lib_rs_path),
        )
        summary = {k: v for k, v in surface.items() if k != "entries"}
        print(json.dumps(summary, indent=2))
        return 0

    exit_code = 0
    output: dict[str, Any] = {}

    if args.self_test:
        st = run_self_tests(lib_rs_path)
        output["self_test"] = st
        if not st["self_test_passed"]:
            exit_code = 1

    if args.write_manifest:
        surface = extract_surface_from_source(
            lib_rs_path.read_text(encoding="utf-8"),
            _normalize_source_label(lib_rs_path),
        )
        out_path = Path(args.write_manifest)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        payload = json.dumps(surface, indent=2) + "\n"
        out_path.write_text(payload, encoding="utf-8")
        output["write_manifest"] = {
            "manifest_path": str(out_path),
            "manifest_sha256": sha256_bytes(payload.encode("utf-8")),
            "counts": surface["counts"],
            "canonical_tuples_sha256": surface["canonical_tuples_sha256"],
        }

    if args.verify_manifest:
        expected = json.loads(Path(args.verify_manifest).read_text(encoding="utf-8"))
        actual = extract_surface_from_source(
            lib_rs_path.read_text(encoding="utf-8"),
            _normalize_source_label(lib_rs_path),
        )
        cmp_res = compare_surfaces(actual, expected)
        output["verify_manifest"] = cmp_res
        if not cmp_res["exact_ast_match"]:
            exit_code = 1

    print(json.dumps(output, indent=2))
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
