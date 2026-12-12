#!/usr/bin/env python3
"""Read the pushed ref and independently fetch commit and key blob bytes from GitHub."""
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import sys

REPOSITORY = "cosmosapjw-quantum/vigilode"
REF = "refs/heads/research/vigilode-rc-repair-20261212"


def run(*args):
    return subprocess.check_output(args)


def gh(endpoint, *fields):
    return json.loads(run("gh", "api", "-X", "GET", f"repos/{REPOSITORY}/{endpoint}", *fields))


def main():
    commit, tree, crates = run("git", "rev-parse", "HEAD", "HEAD^{tree}", "HEAD:crates").decode().split()
    ref = run("git", "ls-remote", "origin", REF).decode().strip().split()
    if ref != [commit, REF]:
        raise SystemExit("Remote ref identity mismatch")
    remote = gh(f"git/commits/{commit}")
    if (remote["sha"], remote["tree"]["sha"]) != (commit, tree):
        raise SystemExit("Remote commit/tree mismatch")
    local_parents = run("git", "show", "-s", "--format=%P", commit).decode().split()
    if [p["sha"] for p in remote["parents"]] != local_parents:
        raise SystemExit("Remote parent mismatch")
    root_tree = gh(f"git/trees/{tree}")["tree"]
    if not any(item["path"] == "crates" and item["sha"] == crates for item in root_tree):
        raise SystemExit("Remote crates tree mismatch")
    files = {}
    for file in sys.argv[1:]:
        entry = gh(f"contents/{file}", "-f", f"ref={commit}")
        if entry["encoding"] != "base64":
            raise SystemExit(f"Could not read blob bytes: {file}")
        body = base64.b64decode(entry["content"])
        blob = run("git", "rev-parse", f"{commit}:{file}").decode().strip()
        if blob != entry["sha"] or body != run("git", "cat-file", "blob", blob):
            raise SystemExit(f"Remote file identity mismatch: {file}")
        if body != Path(file).read_bytes():
            raise SystemExit(f"Dirty local file: {file}")
        files[file] = {"git_blob": blob, "sha256": hashlib.sha256(body).hexdigest()}
    print(json.dumps({"ref": REF, "commit": commit, "tree": tree, "crates_tree": crates,
                      "parents": local_parents, "files": files}, indent=2))


if __name__ == "__main__":
    main()
