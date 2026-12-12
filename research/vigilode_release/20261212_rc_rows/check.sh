#!/usr/bin/env bash
# From repo root. Read only the selected development evidence.
set -euo pipefail
R=research/vigilode_release/20261212_rc_rows
O=research/vigilode_release/20261212_rc_repair
fix=fixtures/rodas5p_coefficients_snapshot.json
sha256sum -c "$R/INPUTS.sha256"
sha256sum -c "$R/OUTPUTS.sha256"
python3 -B "$R/derive.py" "$fix" | cmp - "$R/DERIVATION.json"
python3 -B "$O/check_stage_range.py" "$fix" | cmp - "$O/STAGE_RANGE_RESULT.json"
python3 -B "$R/evidence_controls.py"
python3 -B "$R/verify.py" | cmp - "$R/RESULT.json"
echo "Evidence agrees with this development snapshot. Release HOLD."
