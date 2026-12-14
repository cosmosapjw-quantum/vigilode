#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
ARCHIVE_MODE=0
if [[ "${1:-}" == "--archive" ]]; then
  ARCHIVE_MODE=1
fi

echo "[check.sh] Verifying 32 deliverables, SHA-256 manifests, governance, and negative controls..."
if [[ "$ARCHIVE_MODE" -eq 1 ]]; then
  python3 -B "$SCRIPT_DIR/verify.py" --packet "$SCRIPT_DIR" --repo-root "$REPO_ROOT" --archive
else
  python3 -B "$SCRIPT_DIR/verify.py" --packet "$SCRIPT_DIR" --repo-root "$REPO_ROOT"
fi

echo "[check.sh] Running tools/autosim_vigilode unit tests..."
PYTHONPATH="$REPO_ROOT/tools/autosim_vigilode:$REPO_ROOT/tools/mathharness_vigilode" \
  python3 -B -m unittest discover -s "$REPO_ROOT/tools/autosim_vigilode/tests" -v

if [[ "$ARCHIVE_MODE" -eq 0 && -f "$REPO_ROOT/research/vigilode_release/20261213_rc_mass_cost/pins.py" ]]; then
  echo "[check.sh] Verifying 120/120 Epoch v3 pins and solve.rs zero diff..."
  (cd "$REPO_ROOT" && python3 -B research/vigilode_release/20261213_rc_mass_cost/pins.py)
  if [[ -d "$REPO_ROOT/.git" || -f "$REPO_ROOT/.git" ]]; then
    SOLVE_DIFF="$(git -C "$REPO_ROOT" diff --stat -- crates/vigilode/src/solve.rs)"
    if [[ -n "$SOLVE_DIFF" ]]; then
      echo "[check.sh] ERROR: crates/vigilode/src/solve.rs was modified!" >&2
      exit 1
    fi
  fi
fi

echo "[check.sh] PASS: VIGILODE-AUTOSIM-EVOLUTION-v1.0 verification complete."
