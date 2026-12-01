"""Split the 'not reached' module lines of REACHABILITY.json into what is not compiled by default, what is public facade API or declarations, and the rest.
Usage: s_split.py <repo root> <REACHABILITY.json> <out json>"""
import json, re, sys
ROOT, REACH, OUT = sys.argv[1:4]; R = json.load(open(REACH))
def gates(lib):
    out, pend = {}, None
    for l in open(lib, errors="replace").read().split("\n"):
        m = re.match(r"\s*#\[cfg\((.*)\)\]", l)
        if m: pend = m.group(1); continue
        m = re.match(r"\s*(?:pub(?:\([a-z]+\))? )?mod (\w+);", l)
        if m and pend: out[m.group(1)] = pend
        if not l.strip().startswith("#["): pend = None
    return out
G = {"rodas5p_integrators": gates(f"{ROOT}/crates/rodas5p-integrators/src/lib.rs"), "rodas5p_core": gates(f"{ROOT}/crates/rodas5p-core/src/lib.rs"), "vigilode": gates(f"{ROOT}/crates/vigilode/src/lib.rs")}
PUBLIC_FACADE = {"execution_policy", "hybrid_automaton", "split_forcing", "cofactor_chart", "oscillatory_chart"}
RETRO = {"shared_shift_policy", "warp_cubic", "complex_shift_jet", "shared_shift_jet", "fourier_path_candidate", "fourier_path_certificate", "retro_nonlinear", "retro_temporal"}
cats = {k: {"lines": 0, "modules": 0} for k in ("research features not compiled by default or by the probes (research-gates, audit2-*)", "crate roots (lib.rs declarations)", "public facade modules that are not solve entry points", "modules exported only by the retro_research feature", "test-only source file", "compiled, no solve-type entry point links them")}
for m in R["modules"]:
    if m["class"] != "not-reached": continue
    parts = m["module"].split("::"); top = parts[1] if len(parts) > 1 else ""; gate = G.get(m["crate"], {}).get(top, "")
    if "research-gates" in gate or "audit2" in gate: k = list(cats)[0]
    elif m["path"].endswith("/lib.rs"): k = list(cats)[1]
    elif m["crate"] == "vigilode" and top in PUBLIC_FACADE: k = list(cats)[2]
    elif top in RETRO: k = list(cats)[3]
    elif top.endswith("exact_tests"): k = list(cats)[4]
    else: k = list(cats)[5]
    cats[k]["lines"] += m["lines"]; cats[k]["modules"] += 1
tot = R["all"]["total_lines"]; nr = sum(c["lines"] for c in cats.values())
for c in cats.values(): c["share_of_all_lines"] = round(c["lines"] / tot, 4)
json.dump({"total_library_lines": tot, "not_reached_lines": nr, "share_not_reached": round(nr / tot, 4), "split": cats, "solve_type_entry_points_listed": {"default": 3, "with opt-in": 54, "with cargo features": 75}, "note": "the project put the research gate modules behind a feature in commit 67b71bd2 (2026-11-24); they are counted here as not compiled"}, open(OUT, "w"), indent=1)
for k, v in cats.items(): print(v["lines"], v["share_of_all_lines"], k)
