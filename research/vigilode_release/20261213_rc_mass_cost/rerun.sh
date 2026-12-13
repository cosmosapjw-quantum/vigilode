#!/usr/bin/env bash
# Reproducible development replay script for VIGILODE-RC-MASS-COST.
# Run from repo root with an external absolute work directory path.
set -euo pipefail
unset PYTHONOPTIMIZE
P=${1:?new external absolute path}
[[ $P = /* && ! -e $P ]] || { echo "need new absolute path" >&2; exit 2; }
mkdir -p -- "$P"
R=research/vigilode_release/20261213_rc_mass_cost
export CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true RUST_TEST_THREADS=1
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1
export CARGO_TARGET_DIR="$P/target"

bash "$R/check.sh" >"$P/input-check.log"
python3 -B "$R/oracle.py" "$P/ORACLE.json"
cmp "$P/ORACLE.json" "$R/ORACLE.json"
timeout 600 cargo test --locked --offline -p rodas5p-integrators --lib stage_clients::mass_dense::tests -- --test-threads=1 >"$P/lib_mass_dense.log" 2>&1
timeout 600 cargo test --locked --offline -p vigilode --test mass_cost_contracts --test mass_residual_extent --test mass_safe_regression --test mass_range_regression --test mass_fast_contracts --test epoch_v3_mass_default_witness --test default_path_golden -- --test-threads=1 >"$P/vigilode_tests.log" 2>&1
timeout 600 cargo test --locked --offline -p rodas5p-integrators --test mass_dense_alloc_contracts --test mass_banded_sparse_client_contracts -- --test-threads=1 >"$P/core_tests.log" 2>&1
timeout 600 cargo fmt --all -- --check
echo "RC-MASS-COST core replay verified under $P. Official 0.3.0-exp.2 release remains HOLD."
