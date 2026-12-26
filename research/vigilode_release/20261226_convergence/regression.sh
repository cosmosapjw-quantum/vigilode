#!/usr/bin/env bash
set -euo pipefail
profile=${PROFILE:-dev}
case "$profile" in
    dev) bin=debug ;;
    measurement) bin=measurement ;;
    *) echo "use dev or measurement" >&2; exit 2 ;;
esac
: "${CARGO_TARGET_DIR:?use an isolated absolute path}"
export RUST_TEST_THREADS=1 CARGO_INCREMENTAL=0 RAYON_NUM_THREADS=1
unset VIGILODE_UPDATE_GOLDEN
cargo test --profile "$profile" --locked --offline --no-fail-fast -p rodas5p-integrators -p vigilode \
  --test mass_fast_client_contracts --test mass_dense_alloc_contracts \
  --test mass_cost_contracts --test mass_safe_regression --test mass_range_regression \
  --test mass_residual_extent --test mass_fast_contracts --test default_path_golden \
  --test rc_dag_h20_assembly_and_coupled_dae --test epoch_v3_mass_default_witness \
  --test autosim_evolution_contracts --test rc_dag_m43_portfolio_and_bridges
cargo test --profile "$profile" --locked --offline -p rodas5p-integrators --lib mass_dense
