#!/usr/bin/env python3
"""Verify all immutable protected files in BASELINE_IDENTITY.json match exact SHA-256."""
from __future__ import annotations

import hashlib
import json
import pathlib
import sys

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-next-20261206")
BASE = WT / "research/vigilode_release/20261206_next/BASELINE_IDENTITY.json"


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    data = json.loads(BASE.read_text())
    pins = data["immutable_protected_files"]
    mismatches = []
    for rel, meta in sorted(pins.items()):
        p = WT / rel
        if not p.exists():
            mismatches.append({"path": rel, "reason": "MISSING"})
            continue
        actual_sha = sha256_file(p)
        actual_bytes = p.stat().st_size
        if actual_sha != meta["sha256"] or actual_bytes != meta["bytes"]:
            mismatches.append(
                {
                    "path": rel,
                    "expected_sha256": meta["sha256"],
                    "actual_sha256": actual_sha,
                    "expected_bytes": meta["bytes"],
                    "actual_bytes": actual_bytes,
                }
            )
    report = {
        "checked_count": len(pins),
        "all_match": len(mismatches) == 0,
        "mismatches": mismatches,
    }
    print(json.dumps(report, indent=2))
    return 0 if not mismatches else 1


if __name__ == "__main__":
    sys.exit(main())
