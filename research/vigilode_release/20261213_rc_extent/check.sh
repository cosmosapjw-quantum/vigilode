#!/usr/bin/env bash
# Scoped development evidence. No access to confirmation data.
set -euo pipefail
unset PYTHONOPTIMIZE
R=research/vigilode_release/20261213_rc_extent
sha256sum -c --quiet "$R/INPUTS.sha256"
sha256sum -c --quiet "$R/OUTPUTS.sha256"
python3 -B "$R/verify.py" | cmp - "$R/RESULT.json"
if [[ -e .git ]]; then
    python3 -B "$R/pins.py" | cmp - "$R/PINS.json"
else
    python3 -B "$R/pins.py" --archive
fi
echo "RC-EXTENT: selected development evidence matches. Cost target missed. HOLD."
