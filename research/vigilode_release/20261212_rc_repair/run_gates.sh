#!/usr/bin/env bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd)
out=$1
run() {
    local name=$1 limit=$2
    shift 2
    python3 -B "$scripts/run_evidence.py" "$out/$name" "$limit" "$@" || true
}
build_tests() {
    local package=$1
    shift
    local flags=()
    for test in "$@"; do flags+=(--test "$test"); done
    run "$package-build" 600 cargo +1.94.1 test --locked --offline --no-run \
        -p "$package" --message-format=json "${flags[@]}"
    for test in "$@"; do
        local executable
        executable=$(python3 -c 'import json,sys; print(next(x["executable"] for x in json.load(open(sys.argv[1]))["artifacts"] if x["name"] == sys.argv[2] and x["executable"]))' "$out/$package-build/receipt.json" "$test")
        if [[ "$test" == mass_dense_alloc_contracts ]]; then
            run "$test" 150 "$executable" --exact rl_n10_banded_and_sparse_mass_alloc_report --nocapture
        else
            run "$test" 150 "$executable"
        fi
    done
}
build_tests vigilode epoch_v3_mass_default_witness mass_fast_contracts unified_frontend_contracts default_path_golden
build_tests rodas5p-integrators mass_fast_client_contracts mass_banded_sparse_client_contracts mass_dense_alloc_contracts epoch_v3_source_baseline_contracts
run fmt 150 cargo +1.94.1 fmt --all --check
run clippy 600 cargo +1.94.1 clippy --locked --offline -p vigilode -p rodas5p-integrators --lib --message-format=json
run feature-no-default 600 cargo +1.94.1 check --locked --offline -p rodas5p-integrators --no-default-features --message-format=json
run feature-research 600 cargo +1.94.1 check --locked --offline -p rodas5p-integrators --features research-gates --message-format=json
run feature-vigilode 600 cargo +1.94.1 check --locked --offline -p vigilode --features polynomial-events,structured --message-format=json
