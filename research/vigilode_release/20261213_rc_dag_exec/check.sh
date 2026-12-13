#!/usr/bin/env bash
# Offline self-verification for research/vigilode_release/20261213_rc_dag_exec.
# Verifies OQ-6 zero protected files, frozen upstream check.sh (608 inputs),
# INPUTS/OUTPUTS SHA-256, S02 20/20 negative controls, M30 6/6 evaluator self-tests,
# and M30 7,315/7,315 masks with 0 PENDING.
set -euo pipefail
unset PYTHONOPTIMIZE

ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$ROOT"

D_PREV=research/vigilode_release/20261213_rc_production_dag
D_EXEC=research/vigilode_release/20261213_rc_dag_exec

PROT=$(find . -iname '*holdout*' -o -iname '*confirmatory*' | wc -l)
if [[ "$PROT" -ne 0 ]]; then
  echo "OQ-6 violation: found $PROT protected file(s) on disk" >&2
  exit 2
fi

bash "$D_PREV/check.sh" >/dev/null
sha256sum -c "$D_EXEC/INPUTS.sha256" >/dev/null
sha256sum -c "$D_EXEC/OUTPUTS.sha256" >/dev/null

python3 -B "$D_EXEC/harness/hardened_verify.py" "$ROOT" >/dev/null
python3 -B "$D_EXEC/nodes/M30/coevolution_evaluator.py" --self-test >/dev/null

python3 -B - "$D_EXEC/nodes/M30/masks_7315_reconciled.jsonl.gz" "$D_EXEC/SUMMARY.json" <<'PY'
import gzip, json, sys
from pathlib import Path

rows = [json.loads(line) for line in gzip.decompress(Path(sys.argv[1]).read_bytes()).splitlines() if line.strip()]
assert len(rows) == 7315, f"expected 7315 masks, got {len(rows)}"
pending = [r for r in rows if r.get("status") == "PENDING"]
assert len(pending) == 0, f"expected 0 PENDING masks, got {len(pending)}"
summary = json.loads(Path(sys.argv[2]).read_text())
assert summary["ledger_final"]["records"] == 19
assert summary["ledger_final"]["ready_development"] == []
assert summary["ledger_final"]["requires_action"] == ["H00"]
assert summary["release_posture"] == "0.3.0-exp.2 HOLD"
assert summary["original_G0_achieved"] is False
assert summary["oq6_locked"] is True
PY

echo "RC-DAG-EXEC: 19/19 reachable dev nodes verified (20/20 S02 NC, 6/6 M30 NC, 7315/7315 masks 0 PENDING, 608/608 frozen inputs intact). Ready for H00 owner review. HOLD."
