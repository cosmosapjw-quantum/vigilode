#!/usr/bin/env bash
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
unit=research/vigilode_rdi/T1
out=${1:?provide a new output directory}
mkdir -p "$out"
: "${CARGO_TARGET_DIR:?measurement build target needed}"
binary="$CARGO_TARGET_DIR/measurement/examples/rdi_t1"
export PYTHONPATH="$PWD/tools/mathharness_vigilode"
export PYTHONDONTWRITEBYTECODE=1 RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
fixed=(prlimit --as=8589934592:8589934592 -- taskset -c "${T1_CPU:-0}" timeout 120s)
"${fixed[@]}" "$binary" > "$out/NATIVE.json"
"${fixed[@]}" "$binary" --timing > "$out/TIMING.json"
"${fixed[@]}" python3 "$unit/check_native.py" --dir "$out"
"${fixed[@]}" python3 -m unittest discover -s tools/mathharness_vigilode/tests -v > "$out/HARNESS_TESTS.log" 2>&1
sha256sum "$binary" > "$out/BINARY.sha256"
