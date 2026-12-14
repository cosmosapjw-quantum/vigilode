#!/usr/bin/env bash
# Plan-only development verification. Invoke from checkout or selective restore root.
set -euo pipefail
unset PYTHONOPTIMIZE
export PYTHONDONTWRITEBYTECODE=1
D=research/vigilode_release/20261214_production_continuation
sha256sum -c --quiet "$D/INPUTS.sha256"
sha256sum -c --quiet "$D/OUTPUTS.sha256"
python3 -B "$D/test_plan.py"
python3 -B "$D/catalog.py" | cmp - "$D/AUDIT.json"
python3 -B "$D/advisor.py"
echo "Development checks only. No solver or release approval."
