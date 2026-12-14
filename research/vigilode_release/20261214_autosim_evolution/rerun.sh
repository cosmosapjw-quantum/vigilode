#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: bash rerun.sh <NEW_EXTERNAL_OUTPUT_DIR>" >&2
  exit 2
fi

OUT_DIR="$1"
if [[ -e "$OUT_DIR" ]]; then
  echo "ERROR: output directory already exists (refusing to overwrite): $OUT_DIR" >&2
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
mkdir -p "$OUT_DIR/target" "$OUT_DIR/db" "$OUT_DIR/out"

export CARGO_TARGET_DIR="$OUT_DIR/target"
export CARGO_BUILD_JOBS=4
export RUST_TEST_THREADS=1
export RAYON_NUM_THREADS=1
export OPENBLAS_NUM_THREADS=1
export OMP_NUM_THREADS=1
export PYTHONPATH="$REPO_ROOT/tools/autosim_vigilode:$REPO_ROOT/tools/mathharness_vigilode"

echo "[rerun.sh] 1/4 Building measurement binaries..."
(cd "$REPO_ROOT" && RUSTFLAGS="-C target-cpu=native" cargo build -p vigilode \
  --example autosim_evolution_bench --example autosim_evolution_alloc \
  --profile measurement --locked --offline)

BENCH_BIN="$OUT_DIR/target/measurement/examples/autosim_evolution_bench"
ALLOC_BIN="$OUT_DIR/target/measurement/examples/autosim_evolution_alloc"

echo "[rerun.sh] 2/4 Running allocation audit and contract tests..."
"$ALLOC_BIN" > "$OUT_DIR/out/alloc_audit.json"
(cd "$REPO_ROOT" && cargo test -p vigilode --test autosim_evolution_contracts --locked --offline)

echo "[rerun.sh] 3/4 Running space enumeration, exact screen, pilot evolution, and ablations..."
python3 -B -m autosim_vigilode.cli enumerate --repo "$REPO_ROOT" --db "$OUT_DIR/db/provenance.sqlite" > "$OUT_DIR/out/search_space.json"
python3 -B -m autosim_vigilode.cli evolve --db "$OUT_DIR/db/provenance.sqlite" --bench-bin "$BENCH_BIN" --generations 4 --target-unique 128 --native-budget 32 > "$OUT_DIR/out/evolution.json"
python3 -B -m autosim_vigilode.cli ablate --bench-bin "$BENCH_BIN" > "$OUT_DIR/out/ablate_coev.json"
python3 -B -m autosim_vigilode.cli report --db "$OUT_DIR/db/provenance.sqlite" --out-dir "$OUT_DIR/out"

echo "[rerun.sh] 4/4 Running Williams 4-block diagnostic smoke..."
taskset -c 8 "$BENCH_BIN" --williams-bench --blocks 4 > "$OUT_DIR/out/williams_4block.json"
echo "[rerun.sh] COMPLETE: outputs in $OUT_DIR/out"
