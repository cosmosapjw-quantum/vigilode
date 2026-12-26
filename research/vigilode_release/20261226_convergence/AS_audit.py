"""Read-only classification of the 20261214 archived request/response evidence."""
from collections import Counter
import json
import sqlite3
from pathlib import Path
import sys

from autosim_vigilode.binding import check_response, unbound_axes
from autosim_vigilode.native_runner import build_eval_request, file_sha256

p = Path(sys.argv[1]).resolve()
digest = file_sha256(p)
if digest != "a79bc9774e0f4cf367385ebeff78802dd2f86a77fb4644ed3b4e2ff1b740679e":
    raise ValueError("not the archived 20261214 ledger")
db = sqlite3.connect(f"{p.as_uri()}?mode=ro&immutable=1", uri=True)
counts = Counter()
for spec, raw, disposition, binary_sha in db.execute(
    "SELECT spec_json,raw_json,disposition,binary_sha FROM evaluations JOIN candidates USING(candidate_id)"
):
    s, r = json.loads(spec), json.loads(raw)
    status = "unbound" if unbound_axes(s) else "fixed_abi_compatible"
    counts["all_" + status] += 1
    counts["original_" + disposition] += 1
    if binary_sha == "bound":
        counts["binary_placeholder"] += 1
    if "cases" in r:
        counts["with_cases_" + status] += 1
        check_response(build_eval_request(s), r)
        counts["case_schema_valid"] += 1
db.close()
print(json.dumps({"ledger_sha256": digest, "counts": counts}, sort_keys=True, indent=2))
