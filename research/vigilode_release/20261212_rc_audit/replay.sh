#!/usr/bin/env bash
# Run at the root of a clean, local checkout of the research commit.
set -euo pipefail
R="$(cd "$(dirname "$0")" && pwd)"
test "$(git rev-parse HEAD:crates)" = 12d8be1a4effd4e1d1156aceeb86cab38c7a6a82
git diff --quiet HEAD -- crates Cargo.toml Cargo.lock rust-toolchain.toml fixtures
export P="$(mktemp -d)" R CARGO_BUILD_JOBS=3 RAYON_NUM_THREADS=1 RUST_TEST_THREADS=1 OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1
echo "Outputs $P"
mkdir "$P/results"
cp "$R"/*.rs "$R"/*.sh "$R"/*.patch "$R"/*.py "$P/results/"
export R="$P/results" CARGO_TARGET_DIR="$P/target"
python3 -B "$R/adversarial_controls.py" >"$R/controls.json"
timeout 600 cargo test --locked --offline -p vigilode --test epoch_v3_mass_default_witness --test mass_fast_contracts --test default_path_golden --test unified_frontend_contracts -- --test-threads=1
bash "$R/redgreen.sh" base
bash "$R/probe.sh" range base
bash "$R/probe.sh" path base 2>&1
cp "$P/path-base.stderr" "$R/path-base.log"
bash "$R/guard_test.sh"
timeout 420 cargo test --locked --offline -p rodas5p-integrators --test epoch_v3_source_baseline_contracts -- --test-threads=1
bash "$R/optimized.sh"
python3 -B "$R/verify.py" | tee "$R/RESULT.json"
