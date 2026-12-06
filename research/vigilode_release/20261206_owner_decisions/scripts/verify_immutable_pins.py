#!/usr/bin/env python3
"""Verify immutable protected file pins and Epoch v1 lineage byte identity."""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--mode", choices=["commit1", "commit2"], default="commit1")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    here = Path(__file__).resolve().parent
    unit_root = here.parent
    repo_root = unit_root.parents[2]
    baseline = json.loads((unit_root / "BASELINE_IDENTITY.json").read_text())

    checks = {}
    mismatches = []

    groups = ["immutable_protected_files", "epoch_v1_lineage_files", "prior_unit_receipt_files"]
    for group in groups:
        for rel, spec in baseline[group].items():
            p = repo_root / rel
            if not p.is_file():
                mismatches.append({"group": group, "path": rel, "reason": "missing"})
                checks[rel] = {"group": group, "match": False, "reason": "missing"}
                continue
            actual_sha = sha256_file(p)
            actual_bytes = p.stat().st_size
            ok = actual_sha == spec["sha256"] and actual_bytes == spec["bytes"]
            checks[rel] = {
                "group": group,
                "expected_sha256": spec["sha256"],
                "actual_sha256": actual_sha,
                "expected_bytes": spec["bytes"],
                "actual_bytes": actual_bytes,
                "match": ok,
            }
            if not ok:
                mismatches.append(
                    {
                        "group": group,
                        "path": rel,
                        "expected_sha256": spec["sha256"],
                        "actual_sha256": actual_sha,
                    }
                )

    result = {
        "schema": "vigilode.owner-decisions.immutable-pins-check.v1",
        "mode": args.mode,
        "repo_root": str(repo_root),
        "total_checked_unique_files": len(checks),
        "all_match": len(mismatches) == 0,
        "mismatch_count": len(mismatches),
        "mismatches": mismatches,
        "group_counts": {g: len(baseline[g]) for g in groups},
    }
    text = json.dumps(result, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text)
    print(text)
    return 0 if result["all_match"] else 1


if __name__ == "__main__":
    sys.exit(main())
