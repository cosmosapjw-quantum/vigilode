#!/usr/bin/env bash
set -euo pipefail
unset PYTHONOPTIMIZE
export PYTHONDONTWRITEBYTECODE=1

MODE="repo"
if [[ "${1:-}" == "--archive" ]]; then
  MODE="archive"
fi

D=research/vigilode_release/20261214_continuation_exec
sha256sum -c --quiet "$D/INPUTS.sha256"
sha256sum -c --quiet "$D/OUTPUTS.sha256"

if [[ "$MODE" == "archive" ]]; then
  python3 -B "$D/verify_continuation_exec.py" --root . --archive
else
  bash research/vigilode_release/20261214_production_continuation/check.sh
  python3 -B "$D/verify_continuation_exec.py" --root .
fi
echo "Continuation execution packet checks PASSED (mode=$MODE). Release remains 0.3.0-exp.2 HOLD."
