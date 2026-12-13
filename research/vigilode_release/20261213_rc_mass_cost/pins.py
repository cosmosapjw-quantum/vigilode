"""Verify epoch identity without opening any holdout or confirmatory content."""
import json
import hashlib
from pathlib import Path
import subprocess
import sys

base = Path("research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json")
d = json.loads(base.read_bytes())
refs = d["epoch_v1_lineage_files"] + d["crates_delta_since_472004029"]
assert len(set(r["path"] for r in refs)) == len(refs) == 120
n = 0
ids = {}
for row in refs:
    path = Path(row["path"])
    if any(word in str(path).lower() for word in ("holdout", "confirmatory")):
        if "--archive" in sys.argv:
            continue
        meta = subprocess.check_output(["git", "ls-tree", "HEAD", "--", str(path)], text=True)
        assert meta.split()[2] == row["git_blob_sha1"]
        ids[str(path)] = row["git_blob_sha1"]
    else:
        b = path.read_bytes()
        assert hashlib.sha256(b).hexdigest() == row["sha256"], str(path)
        n += 1
assert n == 119
print(json.dumps({"byte_verified": n, "metadata_only": ids}, sort_keys=True))
