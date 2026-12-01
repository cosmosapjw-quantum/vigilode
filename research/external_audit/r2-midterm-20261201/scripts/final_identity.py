"""Final identity check: compare the state recorded at the start of the audit (SOURCE_IDENTITY.json) with the state now. Read-only except the output file.
Usage: final_identity.py <SOURCE_IDENTITY.json> <out json>"""
import datetime, hashlib, json, os, subprocess as S, sys
SRC, OUT = sys.argv[1:3]; b = json.load(open(SRC)); ROOT = "/home/cosmosapjw/vigilode"
def g(*a, cwd=ROOT): return S.run(["git", *a], cwd=cwd, capture_output=True, text=True).stdout.strip()
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
out = {"checked_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"), "differences": [], "worktrees": []}
audit = b["audit_worktree"]["path"]
for w in b["worktrees_before"]:
    if w["path"] == audit: continue
    if not os.path.isdir(w["path"]): out["worktrees"].append({"path": w["path"], "missing": True}); out["differences"].append(f"missing worktree {w['path']}"); continue
    now = {"head": g("rev-parse", "HEAD", cwd=w["path"]), "tracked_changes": len(S.run(["git", "status", "--porcelain=v1", "-uno"], cwd=w["path"], capture_output=True, text=True).stdout.splitlines())}
    out["worktrees"].append({"path": w["path"], "before": {k: w[k] for k in ("head", "tracked_changes")}, "now": now})
    if now["head"] != w["head"] or now["tracked_changes"] != w["tracked_changes"]: out["differences"].append(f"{w['path']}: {w['head'][:8]}/{w['tracked_changes']} -> {now['head'][:8]}/{now['tracked_changes']}")
tag = g("rev-parse", "v0.2.0-scoped-rc2^{commit}"); out["rc2_tag"] = tag
if tag != b["rc2"]["tag_points_to"]: out["differences"].append("rc2 tag moved")
out["remote"] = {"main": g("ls-remote", "origin", "refs/heads/main"), "r2": g("ls-remote", "origin", "refs/heads/research/vigilode-r2-economy-20261201"), "audit_branch": g("ls-remote", "origin", "refs/heads/audit/r2-midterm-20261201") or None, "all_refs_sha": hashlib.sha256(g("ls-remote", "origin").encode()).hexdigest(), "all_refs_sha_before": b["remote_refs_sha"]}
if out["remote"]["main"] != b["remote_main"]: out["differences"].append("remote main changed")
if out["remote"]["r2"] != b["remote_r2_branch"]: out["differences"].append("remote R2 branch changed")
for k, v in b["n06_binaries"].items():
    if os.path.exists(v["path"]) and sha(v["path"]) != v["recorded_sha256"]: out["differences"].append(f"N06 binary {k} changed")
for d, fs in b["preserved_manifests"].items():
    for f, h in fs.items():
        p = f"/home/cosmosapjw/vigilode-preserved/{d}/{f}"
        if not os.path.exists(p) or sha(p) != h: out["differences"].append(f"preserved file changed {d}/{f}")
a = b["local_untracked_agents_md"]
if sha(a["path"]) != a["sha256"]: out["differences"].append("local AGENTS.md changed")
if out["remote"]["audit_branch"]: out["differences_expected"] = ["the audit branch now exists on the remote (pushed by this audit)"]
json.dump(out, open(OUT, "w"), indent=1); print(len(out["worktrees"]), "worktrees;", "differences:", out["differences"] or "none")
