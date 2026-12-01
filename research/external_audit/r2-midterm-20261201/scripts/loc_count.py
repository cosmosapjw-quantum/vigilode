"""Line counts per snapshot read from git objects (no checkout): Rust src, Rust tests, Python, Markdown, number of tracked research files.
The frg_* share and the R2-only part come from git diff --numstat. Usage: loc_count.py <repo> <out json>"""
import json, subprocess as S, sys
R, OUT = sys.argv[1:3]
def sh(*a): return S.run(["git", "-C", R] + list(a), capture_output=True, check=True).stdout
SNAP = {"main_20260826": "8d0c79184", "rc2": "efcad405", "base_r2": "6dc321626720806ff659edc54bd583ee52dae460"}
def classify(p):
    if p.endswith(".rs"):
        if p.startswith("crates/") and "/src/" in p: return "rust_src"
        if p.startswith("crates/") and "/tests/" in p: return "rust_tests"
        return "rust_other"
    if p.endswith(".py"): return "python"
    if p.endswith(".md"): return "markdown"
def lines_at(commit):
    out = {"rust_src": 0, "rust_tests": 0, "rust_other": 0, "python": 0, "markdown": 0, "research_files": 0, "tracked_files": 0}
    ids = {}
    for rec in sh("ls-tree", "-r", "-z", commit).split(b"\0"):
        if not rec: continue
        meta, path = rec.split(b"\t", 1); path = path.decode(errors="replace"); mode, typ, oid = meta.split()
        if typ != b"blob": continue
        out["tracked_files"] += 1
        if path.startswith("research/"): out["research_files"] += 1
        c = classify(path)
        if c: ids.setdefault(oid, []).append(c)
    proc = S.Popen(["git", "-C", R, "cat-file", "--batch"], stdin=S.PIPE, stdout=S.PIPE)
    for oid, cs in ids.items():
        proc.stdin.write(oid + b"\n"); proc.stdin.flush()
        hdr = proc.stdout.readline().split(); n = int(hdr[2]); data = proc.stdout.read(n); proc.stdout.read(1)
        k = data.count(b"\n") + (0 if data.endswith(b"\n") or not data else 1)
        for c in cs: out[c] += k
    proc.stdin.close(); proc.wait(); return out
res = {"snapshots": {k: {"commit": sh("rev-parse", v).decode().strip(), **lines_at(v)} for k, v in SNAP.items()}}
def added(a, b, pred):
    t = 0
    for l in sh("diff", "--numstat", a, b).decode().splitlines():
        f = l.split("\t")
        if len(f) == 3 and f[0].isdigit() and pred(f[2]): t += int(f[0])
    return t
src = lambda p: p.startswith("crates/") and "/src/" in p and p.endswith(".rs")
res["rc2_to_base_src_added"] = added("efcad405", "6dc32162", src)
res["rc2_to_base_src_added_facade_and_sparse"] = added("efcad405", "6dc32162", lambda p: src(p) and (p.startswith("crates/vigilode/src/") or p.endswith("/stage_clients/sparse_lu.rs") or p.endswith("/sparse_direct.rs")))
res["rc2_to_base_src_added_frg_modules"] = added("efcad405", "6dc32162", lambda p: src(p) and "/frg_" in p)
res["r2_branch_src_added_since_uc_base"] = added("c93e9b86", "6dc32162", src)
json.dump(res, open(OUT, "w"), indent=1); print(json.dumps(res, indent=1))
