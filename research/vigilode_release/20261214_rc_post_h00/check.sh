#!/usr/bin/env bash
# Self-contained offline verification for research/vigilode_release/20261214_rc_post_h00.
# Supports both git worktree mode and --archive (.git-less clean-room restore) mode.
# Note: does NOT invoke 20261213_rc_production_dag/check.sh because that frozen upstream
# packet pins pre-H20 hashes of mass_dense.rs, rodas5p_fast.rs, rodas5p_fast_dense.rs, and lib.rs.
set -euo pipefail
unset PYTHONOPTIMIZE
export PYTHONDONTWRITEBYTECODE=1

ARCHIVE_MODE=0
if [[ "${1:-}" == "--archive" ]]; then
  ARCHIVE_MODE=1
elif [[ $# -gt 0 ]]; then
  echo "Usage: $0 [--archive]" >&2
  exit 2
fi

ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$ROOT"

D_DAG=research/vigilode_release/20261213_rc_production_dag
D_MC=research/vigilode_release/20261213_rc_mass_cost
D_EXEC=research/vigilode_release/20261213_rc_dag_exec
D_POST=research/vigilode_release/20261214_rc_post_h00

PROT=$(find . -iname '*holdout*' -o -iname '*confirmatory*' | wc -l)
if [[ "$PROT" -ne 0 ]]; then
  echo "OQ-6 violation: found $PROT protected file(s) on disk" >&2
  exit 2
fi

if [[ "$ARCHIVE_MODE" -eq 1 ]]; then
  if [[ -e .git ]]; then
    echo "Archive mode requires a .git-less clean-room extract" >&2
    exit 2
  fi
  python3 -B "$D_MC/pins.py" --archive >/dev/null
else
  if [[ -e .git ]]; then
    python3 -B "$D_MC/pins.py" >/dev/null
  else
    python3 -B "$D_MC/pins.py" --archive >/dev/null
  fi
fi

sha256sum -c --quiet "$D_POST/INPUTS.sha256"
sha256sum -c --quiet "$D_POST/OUTPUTS.sha256"

python3 -B "$D_DAG/test_track.py" >/dev/null
python3 -B "$D_EXEC/nodes/M30/coevolution_evaluator.py" --self-test >/dev/null
python3 -B "$D_POST/verify_post_h00.py" "$ROOT" >/dev/null

echo "RC-POST-H00: H00..J00 PASS + honest J10 HALT (MAJOR-J10-01/02) verified (H30 432-run C8 <1.20x all dims, 20/20 NC, 6/6 M30 NC, 120/120 Epoch v3 pins, OQ-6 locked). 0.3.0-exp.2 HOLD."
