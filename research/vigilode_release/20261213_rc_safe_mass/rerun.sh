#!/usr/bin/env bash
# Clean offline replay for VIGILODE-RC-SAFE-MASS. Provide one new absolute output directory.
set -euo pipefail
R=research/vigilode_release/20261213_rc_safe_mass
P=${1:?absolute path to new output directory}
[[ $P == /* && ! -e $P ]]
mkdir -p "$P"
export CARGO_TARGET_DIR="$P/target"
export CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=4
export RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1

rustc -Vv > "$P/toolchain.txt"
sha256sum -c "$R/INPUTS.sha256" > "$P/inputs.log"
timeout 600 cargo test --locked --offline -p vigilode \
  --test mass_range_regression \
  --test mass_fast_contracts \
  --test epoch_v3_mass_default_witness \
  --test mass_safe_regression \
  --test default_path_golden \
  -- --test-threads=1 > "$P/vigilode_tests.log" 2>&1
timeout 600 cargo test --locked --offline -p rodas5p-integrators \
  --test mass_banded_sparse_client_contracts \
  --test mass_dense_alloc_contracts \
  --test epoch_v3_source_baseline_contracts \
  -- --test-threads=1 > "$P/integrators_tests.log" 2>&1
bash "$R/check.sh" > "$P/check.log"
echo "VIGILODE-RC-SAFE-MASS offline replay PASS. Official release remains HOLD."
