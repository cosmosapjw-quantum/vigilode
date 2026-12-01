"""E11: compare each node manifest entry with the blob at the node's payload commit, and list files under the node changed after its closeout commit."""
import hashlib, json, os, subprocess as S, sys
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
R = AUDIT_ROOT
def g(*a): return S.run(["git", "-C", R, *a], capture_output=True)
PAY = {"R2-N01": "2c29a11884964e5228bf93b16b440459155224aa", "R2-N02": "3e5034efc018f7917c18a5ce871c6ee998af53af", "R2-N03": "f0644dd095493939bf60bb9b06cedf52e13374c9",
       "R2-N04": "f91b1ebf1de82ba906bc7d8e086e2e0a96deee47", "R2-N05": "3884208f95ac67012aceaed35fc063677811ac15", "R2-N06": "ee28c074eb60469eb1aba22362b5f1833e84510a"}
out = {}; total_bad_at_commit = 0
for node, pc in PAY.items():
    base = f"research/vigilode_r2/{node}"
    d = json.load(open(f"{R}/{base}/ARTIFACT_MANIFEST.json")); ent = d.get('files') or d.get('artifacts') or d.get('entries') or d
    it = ent.items() if isinstance(ent, dict) else [(e.get('path'), e.get('sha256')) for e in ent if isinstance(e, dict)]
    n = mism_now = mism_commit = 0; details = []
    for p, h in it:
        if isinstance(h, dict): h = h.get('sha256')
        if not isinstance(h, str) or len(h) != 64: continue
        n += 1; now = open(f"{R}/{p}", 'rb').read() if os.path.exists(f"{R}/{p}") else (open(f"{R}/{base}/{p}", 'rb').read() if os.path.exists(f"{R}/{base}/{p}") else None)
        if now is None: continue
        if hashlib.sha256(now).hexdigest() != h:
            mism_now += 1
            path = p if os.path.exists(f"{R}/{p}") else f"{base}/{p}"
            b = g("show", f"{pc}:{path}"); same_at_commit = b.returncode == 0 and hashlib.sha256(b.stdout).hexdigest() == h
            if not same_at_commit: mism_commit += 1
            later = g("log", "--format=%h", f"{pc}..HEAD", "--", path).stdout.decode().split()
            details.append({"path": path, "matches_at_payload_commit": same_at_commit, "commits_after": later[:4]})
    changed_after = [l for l in g("log", "--format=%h %ci %s", f"{pc}..HEAD", "--", base).stdout.decode().splitlines()]
    out[node] = {"entries": n, "mismatch_now": mism_now, "mismatch_even_at_payload_commit": mism_commit, "files_changed_in_node_dir_after_payload": changed_after, "details": details}
    print(node, n, "now:", mism_now, "at payload commit:", mism_commit, "later commits in node dir:", changed_after)
# original raw evidence: list of files under the node directories that differ between payload commit and HEAD, excluding the publication-receipt update
json.dump(out, open(sys.argv[1], 'w'), indent=1)
