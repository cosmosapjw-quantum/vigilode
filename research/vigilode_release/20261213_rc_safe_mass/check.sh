#!/usr/bin/env bash
# Offline verification gate for VIGILODE-RC-SAFE-MASS (C9). Run from repo root.
set -euo pipefail
R=research/vigilode_release/20261213_rc_safe_mass
PREV=research/vigilode_release/20261212_rc_rows

# 1. Verify pinned source/fixture inputs and sealed packet outputs
sha256sum -c "$R/INPUTS.sha256" > /dev/null
sha256sum -c "$R/OUTPUTS.sha256" > /dev/null

# 2. Verify previous authoritative 20261212_rc_rows outputs remain 100% untouched
sha256sum -c "$PREV/OUTPUTS.sha256" > /dev/null

# 3. Re-derive R1-R10 mathematics from pinned snapshot fixture and confirm exact match
python3 -B "$R/derive_safe_mass.py" fixtures/rodas5p_coefficients_snapshot.json | cmp - "$R/DERIVATION.json"

# 4. Run strengthened verifier and confirm exact match against sealed RESULT.json
python3 -B "$R/verify_safe_mass.py" | cmp - "$R/RESULT.json"

# 5. Run legacy 5 + new 9 self-failing negative controls and unit tests
python3 -B "$R/evidence_controls_safe_mass.py" | cmp - "$R/raw/evidence_controls_receipt.json"
python3 -B -m unittest -v "$R/test_verify_safe_mass.py"

echo "VIGILODE-RC-SAFE-MASS check.sh PASS (guard 34->0 false_success, CandA 51/0/204, CandB 255/0/0, Release HOLD)"
