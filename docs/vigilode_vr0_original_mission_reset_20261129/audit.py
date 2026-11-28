"""Read-only Git snapshot/branch inventory and actual tableau dependency audit.
Usage: python3 docs/vigilode_vr0_original_mission_reset_20261129/audit.py BASE OUTPUT
The observed ref inventory is live; exact historical replay uses the recorded refs.
No semantic equivalence, runtime reachability, or performance inference from blob equality.
"""
import collections, decimal, hashlib, json, pathlib, subprocess, sys
BASE, OUT = sys.argv[1:]
def git(*args):
    return subprocess.check_output(["git", *args])
def txt(*args):
    return git(*args).decode().strip()
def tree(rev):
    out = {}
    for row in git("ls-tree","-r","-z",rev,"--","crates","Cargo.toml","Cargo.lock","rust-toolchain.toml").split(b"\0"):
        if not row: continue
        meta,p = row.split(b"\t",1)
        mode,kind,oid = meta.decode().split()
        if kind=="blob": out[p.decode("utf-8","surrogateescape")] = (mode,oid)
    return out
def fingerprint(t):
    return hashlib.sha256(json.dumps(sorted(t.items()),ensure_ascii=True,separators=(",",":")).encode()).hexdigest()
def group(p):
    if p.endswith(".rs") and "/src/" in p: return "runtime_source_path"
    if p.endswith(".rs") and ("/tests/" in p or "/examples/" in p): return "test_example_path"
    return "other_path"
b=tree(BASE)
refs=txt("for-each-ref","--no-merged",BASE,"--format=%(refname) %(objectname)","refs/remotes/origin").splitlines()
rows=[]; absent=collections.defaultdict(list); divergent=collections.defaultdict(list)
for line in refs:
    ref,sha=line.split()
    m=tree(sha)
    # Differences at path level only, not a proof that anything is obsolete or novel.
    missing=sorted(p for p in m if p not in b)
    for p in missing: absent[p].append({"ref":ref,"sha":sha,"blob":m[p][1]})
    diff=sorted(p for p in m if p in b and m[p]!=b[p])
    mb=subprocess.run(["git","merge-base","--all",BASE,sha],capture_output=True,text=True)
    mbases=mb.stdout.split()
    introduced=[]
    if len(mbases)==1:
        ancestor=tree(mbases[0])
        introduced=sorted(p for p in m if ancestor.get(p)!=m[p] and b.get(p)!=m[p])
        for p in introduced: divergent[p].append({"ref":ref,"sha":sha,"blob":m[p][1]})
    counts=dict(collections.Counter(group(p) for p in introduced))
    rows.append({"ref":ref,"sha":sha,"source_fingerprint":fingerprint(m),"no_crates":not any(p.startswith("crates/") for p in m),"same_snapshot":m==b,"missing_paths":missing,"different_existing_paths":diff,"merge_bases":mbases,"branch_side_distinct_paths":introduced,"branch_side_counts":counts})
snap=json.loads(git("show",BASE+":fixtures/rodas5p_coefficients_snapshot.json"))
A,C=([list(map(decimal.Decimal,r)) for r in snap[k]] for k in ("A","C"))
n=len(A)
assert n==len(C)==8 and all(len(r)==n for r in A+C)
a=[(j,i) for i in range(n) for j in range(n) if A[i][j]]
c=[(j,i) for i in range(n) for j in range(n) if C[i][j]]
edges=sorted(set(a+c))
assert all(j<i for j,i in edges)
depth=[1]*n
for i in range(n):
    depth[i]=1+max((depth[j] for j,k in edges if k==i),default=0)
assert len(a)==len(c)==len(edges)==28 and max(depth)==8
allrefs=txt("for-each-ref","--format=%(refname) %(objectname)","refs/remotes/origin").splitlines()
allrefs=[x for x in allrefs if not x.startswith("refs/remotes/origin/HEAD ")]
stats={"nonancestor_refs":len(rows),"distinct_snapshots":len(set(r["source_fingerprint"] for r in rows)),"no_crates":sum(r["no_crates"] for r in rows),"same_snapshot":sum(r["same_snapshot"] for r in rows),"refs_with_missing_paths":sum(bool(r["missing_paths"]) for r in rows),"missing_paths":len(absent),"missing_path_types":dict(collections.Counter(group(p) for p in absent)),"branch_side_distinct_path_types":dict(collections.Counter(group(p) for p in divergent)),"unique_mergebase_refs":sum(len(r["merge_bases"])==1 for r in rows),"refs_with_branch_side_runtime_paths":sum(r["branch_side_counts"].get("runtime_source_path",0)>0 for r in rows)}
result={"base":BASE,"base_tree":txt("rev-parse",BASE+"^{tree}"),"base_source_fingerprint":fingerprint(b),"remote_tracking_refs":allrefs,"main":txt("rev-parse","origin/main"),"stats":stats,"refs":rows,"missing_paths":dict(absent),"branch_side_distinct_paths":dict(divergent),"tableau":{"A_edges":len(a),"C_edges":len(c),"union_edges":edges,"stage_depths":depth,"zero_based":True},"limitations":["Refs are locally observed remote-tracking refs; no live remote enumeration claimed","Path/blob comparison does not establish runtime use or semantic superiority; removed/replaced paths need review","Merge-base comparison ignores branch-side deletions; unrelated and multiple-base cases are not classified as unique changes"]}
pathlib.Path(OUT).write_text(json.dumps(result,indent=1,ensure_ascii=True)+"\n")
print(json.dumps(stats,indent=1)); print("tableau depth",depth)
