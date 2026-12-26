#!/usr/bin/env bash
set -euo pipefail

ARCHIVE_MODE=0
if [[ "${1:-}" == "--archive" ]]; then
  ARCHIVE_MODE=1
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "$SCRIPT_DIR/../../.." && pwd)"

echo "=== 1. Verify OUTPUTS.sha256 ==="
(cd "$SCRIPT_DIR" && sha256sum -c OUTPUTS.sha256)

echo "=== 2. Verify RAW_RUNS.jsonl.xz integrity & line count ==="
xz -t "$SCRIPT_DIR/raw_evidence/RAW_RUNS.jsonl.xz"
RAW_LINES="$(xzcat "$SCRIPT_DIR/raw_evidence/RAW_RUNS.jsonl.xz" | wc -l)"
test "$RAW_LINES" -eq 3176
echo "RAW_RUNS.jsonl.xz verified ($RAW_LINES lines)"

echo "=== 3. Verify JSON invariants & governance boundaries ==="
python3 - "$SCRIPT_DIR" <<'PY'
import json, sys
from pathlib import Path

d = Path(sys.argv[1])
res = json.loads((d / "RESULT.json").read_text(encoding="utf-8"))
assert res["unit"] == "VIGILODE-ADV-BENCH-RUST1100-20261215"
assert res["total_raw_records"] == 3176
assert res["duplicate_key_count"] == 0
assert res["counterexample_count"] == 245
assert res["lens_a_strict_matched_pairs_count"] == 549

h30 = json.loads((d / "H30_C8_RUST1100.json").read_text(encoding="utf-8"))
assert h30["total_runs"] == 216
assert h30["all_dims_strict_lt_1_20"] is True
assert h30["all_zero_direct_and_steady_allocs"] is True
assert h30["all_witnesses_guard_eq_final"] is True
assert h30["timing_authority"] == "diagnostic_only"

m46 = json.loads((d / "M46_10ARM_RUST1100.json").read_text(encoding="utf-8"))
assert m46["oq6_holdout_accessed"] is False
assert m46["non_composite_witness_mismatches"] == 0
assert m46["all_10_m41_classes_unchanged_vs_rust_1_94_1"] is True
assert m46["timing_authority"] == "diagnostic_only"

env = json.loads((d / "ENVIRONMENT.json").read_text(encoding="utf-8"))
assert env["crates_tree"] == "cef5ae9fac44b10b5835c0b3e8a5319049d4a29d"
assert env["crates_diff_lines"] == 0
assert env["epoch_v3_pins"]["status"] == "PASS_120_OF_120"
assert env["governance"]["official_release_0_3_0_exp_2"] == "HOLD"
assert env["governance"]["oq6_status"] == "LOCKED"
assert env["governance"]["protected_files_in_worktree"] == 0
assert env["governance"]["original_G0_achieved"] is False
assert env["governance"]["production_default_changed"] is False

for st in (
    "PARITY_SELF_VERIFY.json",
    "DVODE_BUDGET_SELFTEST.json",
    "ARKODE_GAMMA_SELFTEST.json",
    "NO_STEP_CLIPPING_SELFTEST.json",
    "ALLOC_AUDIT_SELFTEST.json",
):
    obj = json.loads((d / "self_tests" / st).read_text(encoding="utf-8"))
    assert (obj.get("passed") is True or obj.get("pass") is True), f"Selftest failed: {st}"

print("JSON_AND_GOVERNANCE_CHECKS_OK")
PY

echo "=== 4. Verify zero OQ-6 protected paths in scope ==="
PROT_CNT="$(find "$ROOT_DIR" -maxdepth 6 \( -iname '*holdout*' -o -iname '*confirmatory*' \) | wc -l)"
test "$PROT_CNT" -eq 0
echo "OQ-6 protected paths count: $PROT_CNT"

if [[ "$ARCHIVE_MODE" -eq 0 ]]; then
  echo "=== 5. Repo-mode Git crates_tree check ==="
  CRATES_TREE="$(git -C "$ROOT_DIR" rev-parse HEAD:crates)"
  test "$CRATES_TREE" = "cef5ae9fac44b10b5835c0b3e8a5319049d4a29d"
  DIFF_CRATES="$(git -C "$ROOT_DIR" diff --stat -- crates/ | wc -l)"
  test "$DIFF_CRATES" -eq 0
  echo "Repo crates_tree=$CRATES_TREE (diff=$DIFF_CRATES)"
else
  echo "=== 5. Archive mode (.git-less clean-room restore) verified ==="
fi

echo "CHECK_SH_PASS"
