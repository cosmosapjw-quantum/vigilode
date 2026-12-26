"""Development --eval-candidate adapter test. Does not access a campaign database."""
import json
import sys
from pathlib import Path
from autosim_vigilode.grammar import seed_candidates
from autosim_vigilode.native_runner import evaluate_candidate_full, file_sha256
from autosim_vigilode.canonicalize import candidate_id

bench = Path(sys.argv[1])
before = file_sha256(bench)
out = []
for i in (4, 5, 6, 8, 5):
    spec = seed_candidates()[i].to_dict()
    if len(out) == 4:
        spec["exact_coefficients"]["b_hat"] = ["1/4", "1/4", "1/4", "1/4"]
        spec["candidate_id"] = candidate_id(spec)
    result = evaluate_candidate_full(
        spec, bench_bin=bench, evaluator_version="v3_fixed_suite",
        execution_route="offline_smoke", source_sha=sys.argv[2],
        rustc_version=sys.argv[3], timeout_s=20,
    )
    out.append(result)
if file_sha256(bench) != before:
    raise RuntimeError("binary changed during smoke")
print(json.dumps(out, indent=2, allow_nan=False))
if [x["native_launched"] for x in out] != [True, True, True, True, False]:
    raise RuntimeError("launch accounting")
if [x["disposition"] for x in out] != ["NUMERICAL_FAILURE", "ADMITTED", "ADMITTED", "ADMITTED", "UNBOUND"]:
    raise RuntimeError("fixture verdict mismatch")
