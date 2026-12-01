"""Audit B: link-time reachability of library modules from the facade.
Two probe binaries keep the addresses of (1) the default entry points and (2) every solve-type entry point of the facade crate.
The linker drops unreferenced functions (section GC), so a module with no code symbol in a binary is not called from those entry points.
Built without optimisation (no inlining), so a called function keeps its own symbol. Over-approximation: an arm that is linked but never selected at run time counts as reachable.
The third probe is the second one built with the facade's opt-in cargo features (structured, polynomial-events) and their entry points.
Usage: s_reachability.py <repo root> <reach_default> <reach_facade> <reach_features> <out json>"""
import collections, hashlib, json, os, re, subprocess as S, sys
ROOT, B_D, B_F, B_X, OUT = sys.argv[1:6]
CR = {"rodas5p_core": "rodas5p-core", "rodas5p_krylov": "rodas5p-krylov", "rodas5p_integrators": "rodas5p-integrators", "vigilode": "vigilode", "vigilode_coupled": "vigilode-coupled"}
mods = {}
for cn, d in CR.items():
    src = f"{ROOT}/crates/{d}/src"
    for dp, _, fs in os.walk(src):
        for f in fs:
            if not f.endswith(".rs"): continue
            p = os.path.join(dp, f); rel = os.path.relpath(p, src)[:-3].split(os.sep)
            if rel[-1] == "mod": rel = rel[:-1]
            if rel in (["lib"], ["main"]): rel = []
            if rel and rel[0] == "bin": continue
            key = "::".join([cn] + rel); txt = open(p, errors="replace").read()
            body = re.split(r"\n#\[cfg\(test\)\]\s*\nmod ", txt)[0]
            mods.setdefault(key, {"crate": cn, "path": f"crates/{d}/src/" + os.path.relpath(p, src), "lines": 0})
            mods[key]["lines"] += body.count("\n") + 1
rx = re.compile(r"^<*(?:&(?:mut )?|dyn |impl )*((?:%s)::[A-Za-z0-9_:]+)" % "|".join(sorted(CR, key=len, reverse=True)))
def symbols(b):
    out = S.run(["nm", "-C", "--defined-only", b], capture_output=True, text=True, check=True).stdout
    per = collections.defaultdict(set)
    for l in out.splitlines():
        f = l.split(None, 2)
        if len(f) < 3 or f[1] not in "tTwW": continue
        name = f[2]; m = rx.match(name)
        if not m: continue
        seg = m.group(1).split("::")
        for k in range(len(seg), 0, -1):
            key = "::".join(seg[:k])
            if key in mods: per[key].add(re.sub(r"::h[0-9a-f]{16}$", "", name)); break
    return per
sd, sf, sx = symbols(B_D), symbols(B_F), symbols(B_X)
rows = []
for k, m in sorted(mods.items()):
    nd, nf, nx = len(sd.get(k, ())), len(sf.get(k, ())), len(sx.get(k, ()))
    cls = "default" if nd else ("opt-in" if nf else ("feature" if nx else "not-reached"))
    rows.append({"module": k, **m, "symbols_default": nd, "symbols_facade": nf, "symbols_features": nx, "class": cls})
CLS = ("default", "opt-in", "feature", "not-reached")
def agg(sel):
    d = collections.OrderedDict()
    for c in CLS:
        r = [x for x in rows if x["class"] == c and sel(x)]; d[c] = {"modules": len(r), "lines": sum(x["lines"] for x in r)}
    t = sum(v["lines"] for v in d.values()); d["total_lines"] = t
    for c in CLS: d[c]["share"] = round(d[c]["lines"] / t, 4) if t else None
    return d
out = {"binaries": {"reach_default": hashlib.sha256(open(B_D, "rb").read()).hexdigest(), "reach_facade": hashlib.sha256(open(B_F, "rb").read()).hexdigest(), "reach_features": hashlib.sha256(open(B_X, "rb").read()).hexdigest()},
       "note": "module lines exclude a trailing #[cfg(test)] module; a partly used module counts with all its lines, so the reachable share is an upper bound",
       "by_crate": {c: agg(lambda x, c=c: x["crate"] == c) for c in CR}, "all": agg(lambda x: True),
       "frg_modules": agg(lambda x: "::frg_" in x["module"]), "modules": rows}
json.dump(out, open(OUT, "w"), indent=1)
for c, v in out["by_crate"].items(): print(c, {k: (x if isinstance(x, int) else (x["modules"], x["lines"], x["share"])) for k, x in v.items()})
print("all", {k: (x if isinstance(x, int) else (x["modules"], x["lines"], x["share"])) for k, x in out["all"].items()})
print("frg", {k: (x if isinstance(x, int) else (x["modules"], x["lines"], x["share"])) for k, x in out["frg_modules"].items()})
