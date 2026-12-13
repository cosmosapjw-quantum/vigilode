#!/usr/bin/env bash
set -uo pipefail
D=$P/final
exec_case(){
    local name=$1
    shift
    timeout 600 "$@" > "$D/$name.log" 2>&1
    local code=$?
    echo "$code" > "$D/$name.rc"
    echo "$name $code"
}
exec_case apis cargo test --no-fail-fast --offline --locked -p vigilode --test epoch_v3_mass_default_witness --test mass_fast_contracts --test mass_range_regression --test mass_residual_extent --test mass_safe_regression -- --test-threads=1
exec_case core cargo test --no-fail-fast --offline --locked -p rodas5p-integrators --test mass_dense_alloc_contracts --test mass_banded_sparse_client_contracts -- --test-threads=1
exec_case libtest cargo test --locked --offline -p vigilode --lib mass_scaling -- --test-threads=1
exec_case ast cargo test --locked --offline -p rodas5p-integrators --test epoch_v3_source_baseline_contracts -- epoch_v3_lib_rs_ast_symbol_export_manifest_remains_identical_to_epoch_v2 --exact
exec_case fmt cargo fmt --all -- --check
exec_case clippy cargo clippy --locked --offline -p vigilode -p rodas5p-integrators --lib
exec_case golden cargo test --locked --offline -p vigilode --test default_path_golden -- --test-threads=1
echo done
