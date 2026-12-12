#!/usr/bin/env python3
"""Collect the precise executable and rlib bytes named by run receipts."""
from collections import defaultdict
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def collect(roots, dest):
    paths = defaultdict(set)
    for root in roots:
        for receipt in root.rglob("receipt.json"):
            item = json.loads(receipt.read_text())
            if "executable_sha256" in item:
                paths[item["executable_sha256"]].add(item["argv"][0])
            for artifact in item["artifacts"]:
                for path, sha in artifact["sha256"].items():
                    paths[sha].add(path)
    dest.mkdir(exist_ok=False, parents=True)
    artifacts = {}
    unavailable = []
    for sha, source_names in sorted(paths.items()):
        names = sorted(source_names)
        for name in names:
            source = Path(name)
            if source.is_file() and digest(source) == sha:
                obj = dest / sha
                # Copy to preserve the bytes independently of later builds.
                shutil.copy2(source, obj)
                artifacts[sha] = {"size": obj.stat().st_size, "mode": oct(os.stat(obj).st_mode & 0o777),
                                  "original_paths": names}
                break
        else:
            unavailable.append({"sha256": sha, "original_paths": names})
    (dest / "ARTIFACTS.json").write_text(json.dumps({"preserved": artifacts, "unavailable": unavailable},
                                                   indent=2) + "\n")
    (dest / "ARTIFACTS.sha256").write_text("".join(f"{sha}  {sha}\n" for sha in artifacts))
    print(f"{len(artifacts)} verified objects, {len(unavailable)} unavailable")
    return int(bool(unavailable))


if __name__ == "__main__":
    *inputs, output = sys.argv[1:]
    sys.exit(collect([Path(p) for p in inputs], Path(output)))
