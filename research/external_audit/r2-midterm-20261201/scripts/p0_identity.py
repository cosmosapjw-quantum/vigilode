"""P0: record identities at the start of the audit (read-only on everything except the output file)."""
import hashlib, json, os, subprocess as S, sys, datetime
ROOT = "/home/cosmosapjw/vigilode"
AUDIT_WT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..", "..", ".."))
BASE = "6dc321626720806ff659edc54bd583ee52dae460"
RC2 = "efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76"
def g(*a, cwd=ROOT): return S.run(["git", *a], cwd=cwd, capture_output=True, text=True).stdout.strip()
def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""): h.update(b)
    return h.hexdigest()
out = {"recorded_at": datetime.datetime.now().astimezone().isoformat(timespec="seconds")}
out["base"] = {"commit": BASE, "tree": g("rev-parse", BASE + "^{tree}")}
out["rc2"] = {"commit": RC2, "tree": g("rev-parse", RC2 + "^{tree}"), "tag_points_to": g("rev-parse", "v0.2.0-scoped-rc2^{commit}")}
out["audit_worktree"] = {"path": AUDIT_WT, "head": g("rev-parse", "HEAD", cwd=AUDIT_WT), "branch": g("branch", "--show-current", cwd=AUDIT_WT)}
wts = []
for line in g("worktree", "list", "--porcelain").split("\n\n"):
    d = dict((l.split(" ", 1) + [""])[:2] for l in line.splitlines() if l)
    if "worktree" not in d: continue
    p = d["worktree"]
    st = S.run(["git", "status", "--porcelain=v1", "-uno"], cwd=p, capture_output=True, text=True).stdout if os.path.isdir(p) else "<missing>"
    wts.append({"path": p, "head": d.get("HEAD"), "branch": d.get("branch"), "tracked_changes": len(st.splitlines())})
out["worktrees_before"] = wts
out["remote_refs_sha"] = hashlib.sha256(g("ls-remote", "origin").encode()).hexdigest()
out["remote_r2_branch"] = g("ls-remote", "origin", "refs/heads/research/vigilode-r2-economy-20261201")
out["remote_main"] = g("ls-remote", "origin", "refs/heads/main")
out["remote_audit_branch_preexisting"] = g("ls-remote", "origin", "refs/heads/audit/r2-midterm-20261201") or None
bins = {}
R2WT = "/home/cosmosapjw/worktrees/vigilode-r2-economy-20261201"
for role in ("rc2", "current"):
    e = json.load(open(f"{R2WT}/research/vigilode_r2/R2-N06/build_{role}/EXECUTION.json"))
    bins[role] = {"path": e["exe"], "recorded_sha256": e["binary_sha256"], "sha256_now": sha(e["exe"]) if os.path.exists(e["exe"]) else None, "recorded_commit": e["commit"]}
out["n06_binaries"] = bins
keep = "/home/cosmosapjw/vigilode-preserved"
out["preserved_manifests"] = {d: {f: sha(f"{keep}/{d}/{f}") for f in os.listdir(f"{keep}/{d}") if f in ("MANIFEST.json", "DELIVERY_RECEIPT.json") or f.endswith(".bundle")}
                               for d in sorted(os.listdir(keep)) if d.startswith("20261201-r2-") or d in ("20261129-vr6c-scoped-delivery", "20261130-v03-n14")}
agents = "/home/cosmosapjw/vigilode/AGENTS.md"
out["local_untracked_agents_md"] = {"path": agents, "sha256": sha(agents), "mtime": datetime.datetime.fromtimestamp(os.path.getmtime(agents)).isoformat(timespec="seconds"), "note": "excluded by .git/info/exclude; not in git history"}
json.dump(out, open(os.path.join(os.path.dirname(__file__), "..", "SOURCE_IDENTITY.json"), "w"), indent=1, ensure_ascii=False)
print("ok", out["base"], len(wts), "worktrees;", out["n06_binaries"]["current"]["sha256_now"] == out["n06_binaries"]["current"]["recorded_sha256"])
