#!/usr/bin/env python3
"""Read-only GitHub commit/tree/blob verification for authorized research publication."""
import argparse
import base64
import datetime
import hashlib
import json
from pathlib import Path
import subprocess

REPO = "cosmosapjw-quantum/vigilode"
BRANCH = "research/v0.3-frg-plan-20261130"
PREFIX = "research/vigilode_v03/N14/"
def sha(data):
    return hashlib.sha256(data).hexdigest()
def git(root, *args):
    return subprocess.check_output(["git", "-C", str(root), *args])
def api(path):
    return json.loads(subprocess.check_output(["gh", "api", "repos/" + REPO + "/" + path], timeout=120))
def main():
    p = argparse.ArgumentParser()
    p.add_argument("--repo", type=Path, required=True)
    p.add_argument("--base", required=True)
    p.add_argument("--phase", choices=["payload", "final"], required=True)
    p.add_argument("--output", type=Path, required=True)
    a = p.parse_args()
    root = a.repo.resolve()
    head = git(root, "rev-parse", "HEAD").decode().strip()
    tree = git(root, "rev-parse", "HEAD^{tree}").decode().strip()
    remote = git(root, "ls-remote", "origin", "refs/heads/" + BRANCH).decode().split()
    assert remote == [head, "refs/heads/" + BRANCH], "remote branch mismatch"
    commit = api("git/commits/" + head)
    assert commit["sha"] == head and commit["tree"]["sha"] == tree
    changed = git(root, "diff", "--name-only", a.base, head).decode().splitlines()
    local = {}
    for entry in git(root, "ls-tree", "-rz", head).split(b"\0"):
        if not entry:
            continue
        ident, path = entry.split(b"\t", 1)
        mode, kind, blob = ident.decode().split()
        local[path.decode()] = {"sha": blob, "mode": mode, "type": kind}
    cache = {}
    def tree_entries(oid):
        if oid not in cache:
            result = api("git/trees/" + oid)
            assert not result.get("truncated")
            cache[oid] = {v["path"]: v for v in result["tree"]}
        return cache[oid]
    def lookup(path):
        oid = tree
        parts = path.split("/")
        for part in parts:
            rec = tree_entries(oid)[part]
            oid = rec["sha"]
        return rec
    n14 = lookup(PREFIX.rstrip("/"))
    n14_items = api("git/trees/" + n14["sha"] + "?recursive=1")
    assert not n14_items.get("truncated")
    remote_files = {PREFIX + r["path"]: r for r in n14_items["tree"] if r["type"] == "blob"}
    matched = []
    for path in changed:
        assert path in local, "unexpected deletion"
        rec = remote_files.get(path) if path.startswith(PREFIX) else lookup(path)
        assert rec is not None and all(rec[k] == local[path][k] for k in ["sha", "mode", "type"]), path
        matched.append({"path":path, "blob":rec["sha"], "mode":rec["mode"]})
    if a.phase == "payload":
        critical = [
            "SSOT.json", "SSOT.md", "research/vigilode_v03/EXECUTION_STATE.json",
            "docs/ssot/vigilode-v0.3-frg-20261130/PLAN_MANIFEST.json",
        ] + [PREFIX + x for x in [
            "REPORT_KO.md", "SOURCE_IDENTITY.json", "SUPPORT_MATRIX.json",
            "RELEASE_MANIFEST.json", "RELEASE_DECISION.json", "DAG_CLOSEOUT.json",
            "NODE_CLOSEOUT.json", "USER_CONTRACT.md", "INDEPENDENT_REVIEW.md",
            "CAPABILITY_EVIDENCE_MAP.json", "INTEGRITY_RESULTS.json",
            "OFFLINE_AND_REPRODUCTION_RESULTS.json", "TEST_INVENTORY.json",
            "ENVELOPE_MANIFEST.json", "run_offline.py", "package_candidate.py",
            "verify_candidate.py", "qualify_package.py", "offline01/EXECUTION.json",
            "package/vigilode-frg-research-20261130-n14.tar.gz",
        ]]
    else:
        critical = changed
    decoded = []
    for path in critical:
        rec = api("git/blobs/" + local[path]["sha"])
        assert rec.get("encoding") == "base64" and rec["sha"] == local[path]["sha"]
        raw = base64.b64decode(rec["content"])
        disk = (root / path).read_bytes()
        assert raw == disk, path
        decoded.append({"path":path, "bytes":len(raw), "sha256":sha(raw), "git_blob":rec["sha"]})
        print(json.dumps({"verified_remote_bytes":path, "bytes":len(raw)}), flush=True)
    refs = git(root, "ls-remote", "origin", "refs/heads/main", "refs/tags/v0.2.0-scoped-rc2").decode().splitlines()
    expected = {"refs/heads/main":"8d0c79184e09efb5bdadc24a6315c60a71a44264",
                "refs/tags/v0.2.0-scoped-rc2":"efcad405a62f8cdd6b4ca8afb84e2f3ea296cf76"}
    assert {line.split()[1]:line.split()[0] for line in refs} == expected
    result = {"schema":1,"node":"V03-N14","phase":a.phase,"status":"VERIFIED",
              "repository":REPO,"branch":BRANCH,"base":a.base,"commit":head,"tree":tree,
              "remote_branch_matches":True,"changed_paths_verified":len(matched),
              "remote_blob_identities":matched,"decoded_files":decoded,
              "decoded_file_count":len(decoded),"decoded_bytes_total":sum(v["bytes"] for v in decoded),
              "protected_refs":expected,
              "solver_release_mutations":0,"main_merge":False,"forced_push":False,
              "verified_at_utc":datetime.datetime.now(datetime.timezone.utc).isoformat()}
    a.output.parent.mkdir(parents=True, exist_ok=True)
    a.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({k:v for k,v in result.items() if k not in {"remote_blob_identities","decoded_files"}},indent=2))
if __name__ == "__main__":
    main()
