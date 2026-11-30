#!/usr/bin/env python3
"""Exhaustive module inventory and pairwise co-use matrix of the VigilODE workspace.

Purpose (node UC-R2 of research/unified_combination_referee_20261201): answer, from the
source tree alone and reproducibly, three questions that earlier inventories left to hand
classification:

  1. Which modules have no executable consumer at all (no test, no example, no other
     module, not the facade)?            -> `exercise` = "none"
  2. Which modules are exercised only by their own tests and never together with another
     mathematical module?                 -> `combined_with` is 0
  3. For every pair of mathematical modules, is there a single Rust file (src, tests,
     examples, benches) that names both?  -> `co_named_pairs`

Method. A module is one `.rs` file under `crates/<crate>/src`. Its *signature* is the set
of public item names declared in it that are (a) at least six characters long and (b)
declared as public in no other module of the workspace (so a hit is unambiguous), plus the
module path segment when the segment itself is unique. A Rust file *names* a module when,
after comments and string literals are removed, it contains a signature identifier as a
whole word or the unique segment in a path position. This is a static name-level relation:
it proves neither execution nor numerical interaction, and a pair marked "never co-named"
may still interact through a generic trait object. It is a lower bound on isolation, good
enough to rank what has never been tried together.

Evidence join. `research/LEDGER.jsonl` rows are attached to a module when the row's
`inputs_sha256`/`outputs_sha256` keys or its `command`/`claim` text name the module file
or its stem. No verdict is inferred here; rows are attached verbatim (id + verdict).

Usage: module_inventory.py <repo root> <output dir>
Writes MODULE_INVENTORY.json, PAIR_MATRIX.json and prints a summary.
"""
from __future__ import annotations

import collections
import itertools
import json
import pathlib
import re
import sys

CRATES = [
    "rodas5p-core",
    "rodas5p-krylov",
    "rodas5p-integrators",
    "vigilode",
    "vigilode-coupled",
    "vigilode-hybrid",
    "vigilode-bench",
    "rodas5p-fair-ab",
    "rodas5p-cli",
]
ITEM = re.compile(
    r"^\s*pub(?:\([a-z: ]+\))?\s+(?:async\s+)?(?:const\s+)?(?:unsafe\s+)?"
    r"(fn|struct|enum|trait|const|static|type)\s+([A-Za-z_]\w*)",
    re.M,
)
LINE_COMMENT = re.compile(r"//[^\n]*")
BLOCK_COMMENT = re.compile(r"/\*.*?\*/", re.S)
STRING = re.compile(r'"(?:\\.|[^"\\])*"')
WORD = re.compile(r"[A-Za-z_]\w*")

# Mathematical threads (owner's vocabulary). A module may carry several tags. Tags are
# assigned by file-name pattern only; the pattern table is the whole classification rule.
THREADS = [
    ("causal", r"causal|transaction|budget"),
    ("jacobian_free_krylov", r"krylov|gmres|gcrodr|lgmres|arnoldi|matrix_free|recycl|shared_shift|shifted|preconditioner"),
    ("derivative_free", r"(^|/)fd\.rs|coloring|rhs_homotopy|certified_fastfirst|inverse_be|nonlinear_be|value_map|secant"),
    ("newton_free_homotopy", r"homotopy|continuation|fixed_point|picard|path_controller|quadratic_branch|actual_k"),
    ("stage_parallel", r"parallel|stage_batch|stage_clients|peer|ppsw|ptsw|ensemble|small_batch|two_way|speculative|coupled_step"),
    ("algebraic_singular_geometry", r"polynomial|sturm|cofactor|pencil|discriminant|resolvent|invariant_module|cayley|schur|quotient|laguerre|leja|chebyshev|bernstein|root|low_rank|bordered"),
    ("dynamical_systems", r"stiffness|lognorm|nonnormal|majorant|chart|switch|hysteresis|margin|oscillat|modal|packet|collective|damped|controller"),
    ("symbolic_dynamics", r"symbolic|hybrid_automaton|route|registry|router|event|guard|reset|selection|work_model|trace|analyzer|automatic"),
    ("homotopy_algebraic_topology", r"graph|cycle|conservat|remap|dictionary|green|warp|crt|involution|fourier|separable|longitude|spatial|mol|sphere"),
    ("certification", r"certif|enclosure|outward|directed|interval|verified|bound|frg_|defect|adjoint|goal"),
    ("exponential", r"exponential|phi|lawson|expm|pexprb"),
    ("classical_integrators", r"bdf|radau|sabr|dopri|explicit|lagged|sequential|rodas5p_fast"),
]
GENERIC_SEGMENTS = {
    "mod", "lib", "main", "tests", "test", "types", "error", "options", "problem", "solve",
    "solution", "output", "block", "parallel", "adaptive", "integrate", "routing", "records",
    "session", "workspace", "prelude", "events", "explicit", "problems", "certification",
    "nonlinear", "exponential", "transaction", "production", "registry", "selection",
    "capabilities", "margin", "structured", "spatial", "unified", "analyzer", "fallback",
    "legs", "router", "adapters", "frontend", "peer", "adjoint", "retained", "portfolio",
}


def strip(text: str) -> str:
    text = BLOCK_COMMENT.sub(" ", text)
    text = LINE_COMMENT.sub(" ", text)
    return STRING.sub('""', text)


def non_test_body(text: str) -> str:
    return text.split("#[cfg(test)]")[0]


def main() -> int:
    root = pathlib.Path(sys.argv[1]).resolve()
    out_dir = pathlib.Path(sys.argv[2])
    out_dir.mkdir(parents=True, exist_ok=True)

    modules: dict[str, dict] = {}
    declared: dict[str, set[str]] = collections.defaultdict(set)
    for crate in CRATES:
        src = root / "crates" / crate / "src"
        if not src.is_dir():
            continue
        for path in sorted(src.rglob("*.rs")):
            rel = path.relative_to(root).as_posix()
            raw = path.read_text(errors="replace")
            code = strip(raw)
            items = sorted({m.group(2) for m in ITEM.finditer(non_test_body(code))})
            segs = [s for s in path.relative_to(src).with_suffix("").parts if s not in ("mod", "lib", "main")]
            modules[rel] = {
                "crate": crate,
                "module": path.relative_to(src).as_posix(),
                "lines": raw.count("\n"),
                "public_items": items,
                "segments": segs,
                "inline_tests": len(re.findall(r"#\[test\]", raw)),
            }
            for item in items:
                declared[item].add(rel)

    seg_owner: dict[str, set[str]] = collections.defaultdict(set)
    for rel, m in modules.items():
        if m["segments"]:
            seg_owner[m["segments"][-1]].add(rel)

    signature: dict[str, set[str]] = {}
    for rel, m in modules.items():
        sig = {i for i in m["public_items"] if len(i) >= 6 and len(declared[i]) == 1}
        last = m["segments"][-1] if m["segments"] else ""
        m["unique_segment"] = bool(last) and len(seg_owner[last]) == 1 and last not in GENERIC_SEGMENTS
        signature[rel] = sig
        m["signature_size"] = len(sig)
        name = m["module"].lower()
        m["threads"] = [tag for tag, pat in THREADS if re.search(pat, name)]

    # Feature gates declared on `mod` lines of each crate root.
    gate: dict[str, str] = {}
    for crate in CRATES:
        lib = root / "crates" / crate / "src" / "lib.rs"
        if not lib.is_file():
            continue
        pending = None
        for line in lib.read_text().split("\n"):
            s = line.strip()
            f = re.match(r'#\[cfg\(feature\s*=\s*"([^"]+)"\)\]', s)
            if f:
                pending = f.group(1)
                continue
            d = re.match(r"(?:pub(?:\([a-z]+\))?\s+)?mod\s+(\w+)\s*;", s)
            if d:
                if pending:
                    gate[f"crates/{crate}/src/{d.group(1)}"] = pending
                pending = None
            elif s and not s.startswith("#["):
                pending = None
    for rel, m in modules.items():
        stem = rel[:-3]
        m["feature_gate"] = next((g for k, g in gate.items() if stem == k or stem.startswith(k + "/")), None)

    # Consumer scan over every Rust file of the workspace.
    token_index: dict[str, set[str]] = collections.defaultdict(set)
    for rel, sig in signature.items():
        for ident in sig:
            token_index[ident].add(rel)
    seg_index = {m["segments"][-1]: rel for rel, m in modules.items() if m.get("unique_segment")}

    consumers: dict[str, dict[str, set[str]]] = {
        rel: {"src": set(), "tests": set(), "examples": set(), "benches": set(), "facade_src": set()}
        for rel in modules
    }
    file_modules: dict[str, set[str]] = {}
    scan_roots = [root / "crates", root / "bench"]
    for base in scan_roots:
        if not base.is_dir():
            continue
        for path in sorted(base.rglob("*.rs")):
            rel = path.relative_to(root).as_posix()
            if "/target/" in rel:
                continue
            code = strip(path.read_text(errors="replace"))
            words = set(WORD.findall(code))
            named: set[str] = set()
            for w in words & token_index.keys():
                named |= token_index[w]
            for seg, owner in seg_index.items():
                if seg in words and re.search(r"(?:::|\bmod\s+)" + re.escape(seg) + r"\b", code):
                    named.add(owner)
            named.discard(rel)
            file_modules[rel] = named
            if "/tests/" in rel:
                kind = "tests"
            elif "/examples/" in rel:
                kind = "examples"
            elif "/benches/" in rel or rel.startswith("bench/"):
                kind = "benches"
            else:
                kind = "src"
            for target in named:
                consumers[target][kind].add(rel)
                if kind == "src" and rel.startswith("crates/vigilode/src/"):
                    consumers[target]["facade_src"].add(rel)

    # Ledger join.
    ledger_rows = []
    ledger = root / "research" / "LEDGER.jsonl"
    if ledger.is_file():
        for line in ledger.read_text().split("\n"):
            if line.strip():
                ledger_rows.append(json.loads(line))
    for rel, m in modules.items():
        stem = pathlib.Path(rel).stem
        hits = []
        for row in ledger_rows:
            keys = list((row.get("inputs_sha256") or {}).keys()) + list((row.get("outputs_sha256") or {}).keys())
            text = f"{row.get('command', '')} {row.get('claim', '')}"
            if rel in keys or (len(stem) >= 8 and re.search(r"\b" + re.escape(stem) + r"\b", text)):
                hits.append({"id": row["id"], "verdict": row["verdict"]})
        m["ledger"] = hits

    # A lib.rs / mod.rs that only declares a module is not a consumer of it.
    declaring = {rel for rel in modules if pathlib.Path(rel).name in ("lib.rs", "mod.rs")}
    for rel, m in modules.items():
        c = consumers[rel]
        m["consumers"] = {k: len(v) for k, v in c.items()}
        m["consumer_files"] = {k: sorted(v)[:8] for k, v in c.items() if v}
        external_src = {f for f in c["src"] if f != rel and f not in declaring}
        facade_users = {f for f in c["facade_src"] if f not in declaring}
        if facade_users or rel.startswith("crates/vigilode/src/"):
            reach = "facade"
        elif external_src:
            reach = "library"
        else:
            reach = "isolated"
        m["reach"] = reach
        tested = bool(c["tests"]) or m["inline_tests"] > 0
        if not tested and not c["examples"] and not c["benches"] and not external_src:
            m["exercise"] = "none"
        elif not tested and not c["examples"] and not c["benches"]:
            m["exercise"] = "indirect-only"
        elif tested:
            m["exercise"] = "tested"
        else:
            m["exercise"] = "example-or-bench-only"

    math = sorted(rel for rel, m in modules.items() if m["threads"] and m["lines"] >= 60)
    math_set = set(math)
    co: dict[tuple[str, str], list[str]] = collections.defaultdict(list)
    for f, named in file_modules.items():
        if f in declaring:
            continue
        present = sorted((named | ({f} if f in modules else set())) & math_set)
        for a, b in itertools.combinations(present, 2):
            if len(co[(a, b)]) < 4:
                co[(a, b)].append(f)
    partner: dict[str, set[str]] = collections.defaultdict(set)
    for (a, b) in co:
        partner[a].add(b)
        partner[b].add(a)
    for rel in math:
        modules[rel]["combined_with"] = len(partner[rel])
        tags = set(modules[rel]["threads"])
        cross = {t for p in partner[rel] for t in modules[p]["threads"]} - tags
        modules[rel]["cross_thread_partners"] = sorted(cross)

    thread_names = [t for t, _ in THREADS]
    thread_pair = {a: {b: 0 for b in thread_names} for a in thread_names}
    thread_pair_possible = {a: {b: 0 for b in thread_names} for a in thread_names}
    for a, b in itertools.combinations(math, 2):
        for ta in modules[a]["threads"]:
            for tb in modules[b]["threads"]:
                if ta == tb:
                    continue
                thread_pair_possible[ta][tb] += 1
                thread_pair_possible[tb][ta] += 1
                if (a, b) in co:
                    thread_pair[ta][tb] += 1
                    thread_pair[tb][ta] += 1

    summary = {
        "modules": len(modules),
        "lines": sum(m["lines"] for m in modules.values()),
        "by_crate": {},
        "exercise": collections.Counter(m["exercise"] for m in modules.values()),
        "reach": collections.Counter(m["reach"] for m in modules.values()),
        "math_modules": len(math),
        "math_never_combined": sum(1 for r in math if modules[r]["combined_with"] == 0),
        "math_pairs_total": len(math) * (len(math) - 1) // 2,
        "math_pairs_co_named": len(co),
        "ledger_rows": len(ledger_rows),
        "modules_without_ledger_row": sum(1 for m in modules.values() if not m["ledger"]),
    }
    for crate in CRATES:
        ms = [m for m in modules.values() if m["crate"] == crate]
        if ms:
            summary["by_crate"][crate] = {
                "modules": len(ms),
                "lines": sum(m["lines"] for m in ms),
                "reach": collections.Counter(m["reach"] for m in ms),
                "exercise": collections.Counter(m["exercise"] for m in ms),
            }

    inv = {
        "schema": "vigilode.uc20261201.module-inventory.v2",
        "method": "static name-level relation; see module docstring",
        "threads": {t: p for t, p in THREADS},
        "summary": summary,
        "modules": [
            {"path": rel, **{k: v for k, v in m.items() if k != "public_items"},
             "public_item_count": len(m["public_items"])}
            for rel, m in sorted(modules.items())
        ],
    }
    (out_dir / "MODULE_INVENTORY.json").write_text(json.dumps(inv, indent=1, sort_keys=True) + "\n")
    pairs = {
        "schema": "vigilode.uc20261201.pair-matrix.v1",
        "math_modules": math,
        "co_named_pairs": [
            {"a": a, "b": b, "witness_files": files} for (a, b), files in sorted(co.items())
        ],
        "thread_pair_co_named": thread_pair,
        "thread_pair_possible": thread_pair_possible,
    }
    (out_dir / "PAIR_MATRIX.json").write_text(json.dumps(pairs, indent=1, sort_keys=True) + "\n")

    print(json.dumps(summary, indent=1, default=dict))
    return 0


if __name__ == "__main__":
    sys.exit(main())
