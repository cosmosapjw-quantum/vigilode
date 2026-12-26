#!/usr/bin/env bash
# Offline replay of development evidence only, from repository root.
set -euo pipefail
D=research/vigilode_release/20261226_convergence
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$PWD/tools/autosim_vigilode:$PWD/tools/mathharness_vigilode"
(cd "$D" && sha256sum --quiet -c SHA256SUMS)
python3 -OB "$D/dag.py"
python3 -B -m unittest discover -s tools/autosim_vigilode/tests
python3 -B -m unittest discover -s tools/mathharness_vigilode/tests -p test_rdi.py
python3 -B "$D/mass_tests.py"
python3 -OB "$D/mass_summary.py"
python3 -B "$D/external/test_replay.py"
python3 -OB "$D/external/replay.py"
python3 -OB "$D/spatial.py" | cmp - "$D/SPATIAL.json"
python3 -B "$D/precision.py" --verify "$D/PRECISION_MEASUREMENT.json"
python3 -B -m mathharness_vigilode rdi-audit | python3 -OB "$D/verify.py" rdi
