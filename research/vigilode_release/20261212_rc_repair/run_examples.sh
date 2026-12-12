#!/usr/bin/env bash
# Arguments: output location, Cargo profile, and standalone example names.
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd)
dest=$1
profile=$2
shift 2
flags=()
for name in "$@"; do flags+=(--example "$name"); done
python3 -B "$scripts/run_evidence.py" "$dest-build" 600 cargo +1.94.1 build --locked --offline \
    --profile "$profile" -p vigilode --message-format=json "${flags[@]}"
for name in "$@"; do
    executable=$(python3 -c 'import json,sys; r=json.load(open(sys.argv[1])); print(next(x["executable"] for x in r["artifacts"] if x["name"] == sys.argv[2] and x["executable"]))' "$dest-build/receipt.json" "$name")
    python3 -B "$scripts/run_evidence.py" "$dest-$name" 150 "$executable"
done
