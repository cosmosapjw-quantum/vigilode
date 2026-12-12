#!/usr/bin/env bash
# Execute from a fresh original or guard checkout with the development sources
# installed. Use a distinct, empty CARGO_TARGET_DIR per source arm.
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd)
out=$1
mkdir -p "$out"
for profile in dev measurement; do
    prefix="$out/$profile"
    python3 -B "$scripts/run_evidence.py" "$prefix-build" 600 cargo +1.94.1 test --locked --offline \
        --profile "$profile" -p vigilode --no-run --message-format=json --test mass_range_regression
    executable=$(python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(next(x["executable"] for x in r["artifacts"] if x["name"] == "mass_range_regression" and x["executable"]))' "$prefix-build/receipt.json")
    code=0
    python3 -B "$scripts/run_evidence.py" "$prefix-mass_range_regression" 150 "$executable" || code=$?
    [[ "$code" == 0 || "$code" == 101 ]]
    bash "$scripts/run_examples.sh" "$out/standalone/$profile" "$profile" \
        rc_repair_range rc_repair_path rc_repair_details rc_repair_scaled_dae
done
