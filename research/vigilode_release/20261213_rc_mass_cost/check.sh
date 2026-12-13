#!/usr/bin/env bash
# Scoped development evidence verification for VIGILODE-RC-MASS-COST.
# No access to confirmation or holdout data (OQ-6).
set -euo pipefail
unset PYTHONOPTIMIZE
R=research/vigilode_release/20261213_rc_mass_cost
sha256sum -c --quiet "$R/INPUTS.sha256"
sha256sum -c --quiet "$R/OUTPUTS.sha256"
python3 -B "$R/verify.py" | cmp - "$R/RESULT.json"
if [[ -e .git ]]; then
    python3 -B "$R/pins.py" | cmp - "$R/PINS.json"
else
    python3 -B "$R/pins.py" --archive >/dev/null
fi
echo "RC-MASS-COST: selected development evidence matches (10/10 negative controls PASS). Cost target missed (<1.20). HOLD."
