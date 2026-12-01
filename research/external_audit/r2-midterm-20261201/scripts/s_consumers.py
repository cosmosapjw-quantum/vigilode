"""Audit B: who refers to the library modules that no facade entry point reaches.
For every such module the public item names that are defined in no other module are collected, and every Rust file of the repository is searched for them as identifiers.
A hit is a textual reference (a distinctive type or function name, or the module as a path segment), not a call; comments and strings are removed first. Usage: s_consumers.py <repo root> <REACHABILITY.json> <out json>"""
import collections, json, os, re, sys
ROOT, REACH, OUT = sys.argv[1:4]
R = json.load(open(REACH)); mods = R["modules"]; cls = {m["path"]: m["class"] for m in mods}
def strip(t):
    t = re.sub(r"//[^\n]*", "", t); t = re.sub(r"/\*.*?\*/", "", t, flags=re.S); return re.sub(r'"(?:\\.|[^"\\])*"', '""', t)
ident = re.compile(r"[A-Za-z_][A-Za-z0-9_]*"); files = {}
for d in ("rodas5p-core", "rodas5p-krylov", "rodas5p-integrators", "vigilode", "vigilode-coupled", "rodas5p-cli", "rodas5p-fair-ab", "vigilode-bench", "vigilode-hybrid"):
    for sub in ("src", "tests", "examples", "benches"):
        b = f"{ROOT}/crates/{d}/{sub}"
        for dp, _, fs in os.walk(b):
            for f in fs:
                if f.endswith(".rs"):
                    p = os.path.join(dp, f); rel = os.path.relpath(p, ROOT); t = open(p, errors="replace").read()
                    c = strip(t); files[rel] = (d, sub, set(ident.findall(c)), set(re.findall(r"([A-Za-z_][A-Za-z0-9_]*)\s*::", c)) | set(re.findall(r"::\s*\{?\s*([A-Za-z_][A-Za-z0-9_]*)", c)))
pub = re.compile(r"^\s*pub(?:\(crate\))? (?:const fn|unsafe fn|fn|struct|enum|trait|const|static|type) ([A-Za-z_][A-Za-z0-9_]*)", re.M)
names = {m["path"]: set(pub.findall(open(f"{ROOT}/{m['path']}", errors="replace").read())) for m in mods}
count = collections.Counter(n for s in names.values() for n in s)
out_rows = []
for m in mods:
    if m["class"] != "not-reached" or m["crate"] not in ("rodas5p_core", "rodas5p_krylov", "rodas5p_integrators") or m["path"].endswith("/lib.rs"): continue
    own = {n for n in names[m["path"]] if count[n] == 1 and ((n[0].isupper() and not n.isupper() and len(n) >= 8) or (n.count("_") >= 2 and len(n) >= 14))}; stem = m["module"].split("::")[-1]
    hit = collections.defaultdict(list)
    for rel, (d, sub, toks, segs) in files.items():
        if rel == m["path"] or rel.endswith("/src/lib.rs") or rel.endswith("/mod.rs"): continue
        if own & toks or (len(stem) >= 6 and stem in segs):
            if sub == "src" and d in ("rodas5p-cli", "rodas5p-fair-ab", "vigilode-bench", "vigilode-hybrid"): k = "research_binaries"
            elif sub == "src": k = "src_reached" if cls.get(rel) in ("default", "opt-in") else "src_not_reached"
            elif sub == "tests": k = "tests"
            else: k = "examples"
            hit[k].append(rel)
    if hit["src_reached"]: c = "named by a reached module (types or cold arms)"
    elif hit["research_binaries"]: c = "research binaries (cli, fair-ab, bench, hybrid)"
    elif hit["examples"]: c = "examples only"
    elif hit["src_not_reached"]: c = "only other unreached modules"
    elif hit["tests"]: c = "tests only"
    else: c = "no reference found"
    out_rows.append({"module": m["module"], "lines": m["lines"], "consumer_class": c, "counts": {k: len(v) for k, v in hit.items()}, "examples_of_reference": {k: v[:3] for k, v in hit.items()}, "unique_public_names": len(own)})
agg = collections.OrderedDict()
for r in out_rows: a = agg.setdefault(r["consumer_class"], {"modules": 0, "lines": 0}); a["modules"] += 1; a["lines"] += r["lines"]
tot = sum(a["lines"] for a in agg.values())
for a in agg.values(): a["share_of_unreached"] = round(a["lines"] / tot, 4)
json.dump({"scope": "modules of rodas5p-core, rodas5p-krylov and rodas5p-integrators in class not-reached of REACHABILITY.json (feature-only modules are a separate class)", "total_unreached_lines": tot, "by_consumer": agg, "modules": sorted(out_rows, key=lambda r: -r["lines"])}, open(OUT, "w"), indent=1)
print("unreached lines", tot)
for k, v in sorted(agg.items(), key=lambda x: -x[1]["lines"]): print(k, v)
