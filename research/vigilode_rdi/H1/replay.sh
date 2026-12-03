#!/usr/bin/env bash
# RDI H1 replay. Run in the H1 evidence checkout. Argument is an output directory.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
cd "$root"
unit=research/vigilode_rdi/H1
dest=${1:?provide an output directory}
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
: "${CARGO_TARGET_DIR:?set CARGO_TARGET_DIR to the H1 measurement build}"
binaries="$CARGO_TARGET_DIR/measurement/examples"
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$root/tools/mathharness_vigilode"
export RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
run=(prlimit --as=8589934592:8589934592 -- taskset -c "${H1_CPU:-0}" timeout 120s)
"${run[@]}" "$binaries/rdi_h1" > "$dest/NATIVE.json"
"${run[@]}" "$binaries/rdi_h1" --coefficients > "$dest/COEFFICIENTS.json"
"${run[@]}" "$binaries/rdi_h1_controls" > "$dest/NATIVE_CONTROLS.json"
"${run[@]}" "$binaries/rdi_h1" --timing > "$dest/IR_TIMING.json"
"${run[@]}" "$binaries/rdi_h1_controls" --timing > "$dest/CONTROL_TIMING.json"
"${run[@]}" python3 "$unit/consume_h0.py" > "$dest/H0_INTAKE.json"
"${run[@]}" python3 "$unit/theory_exact.py" > "$dest/THEORY_EXACT.json"
"${run[@]}" python3 "$unit/independent_oracle.py" --native "$dest/NATIVE.json" --out "$dest/INDEPENDENT_ORACLE.json"
"${run[@]}" python3 "$unit/compare_controls.py" --native "$dest/NATIVE.json" --controls "$dest/NATIVE_CONTROLS.json" --out "$dest/NATIVE_CONTROL_COMPARISON.json"
"${run[@]}" python3 "$unit/c9_probe.py" "$binaries/rdi_h1" > "$dest/C9_PROBE.json"
"${run[@]}" python3 "$unit/check_limits.py" "$binaries/rdi_h1" > "$dest/LIMIT_REPLAY.json"
"${run[@]}" python3 "$unit/ark_stiff_limit.py" --coefficients "$dest/COEFFICIENTS.json" > "$dest/ARK_STIFF_LIMIT.json"
"${run[@]}" python3 -m mathharness_vigilode rdi-audit --native-binary "$binaries/rdi_h1" > "$dest/mutation_replay.json"
"${run[@]}" python3 "$unit/test_oracle.py" -v > "$dest/oracle_tests.log" 2>&1
"${run[@]}" python3 -m unittest discover -s tools/mathharness_vigilode/tests -v > "$dest/mutation_tests.log" 2>&1
sha256sum "$binaries/rdi_h1" "$binaries/rdi_h1_controls" > "$dest/BINARIES.sha256"
