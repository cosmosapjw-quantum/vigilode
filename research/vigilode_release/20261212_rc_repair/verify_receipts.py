#!/usr/bin/env python3
"""Recheck all preserved runs' source and log hashes without relying on build caches."""
import hashlib
import json
from pathlib import Path
import sys

KEYS = {"sources.sha256": "manifest_sha256", "stdout": "stdout_sha256",
        "stderr": "stderr_sha256", "resources": "resources_sha256"}


def main():
    root = Path(sys.argv[1])
    seen = []
    for receipt in sorted(root.rglob("receipt.json")):
        row = json.loads(receipt.read_bytes())
        for filename, key in KEYS.items():
            file = receipt.with_name(filename)
            with file.open("rb") as stream:
                got = hashlib.file_digest(stream, "sha256").hexdigest()
            if got != row[key]:
                raise SystemExit(f"Mismatch in preserved raw bytes: {file}")
        seen.append({"run": str(receipt.parent.relative_to(root)), "commit": row["commit"],
                     "exit_code": row["exit_code"], "classification": row["classification"]})
    if not seen:
        raise SystemExit("Missing run evidence")
    print(json.dumps(seen, indent=2))


if __name__ == "__main__":
    main()
