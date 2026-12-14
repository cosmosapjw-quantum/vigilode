#!/usr/bin/env bash
# Fast zero-Cargo-lock rustc linker using the exact coherent workspace rlib map.
# Usage: rustc_link.sh <source.rs> <output_bin> [extra_crate ...]
set -euo pipefail
SRC=${1:?source .rs file}
OUT=${2:?output binary path}
shift 2 || true
EXEC_ROOT=${EXEC_ROOT:-/home/cosmosapjw/vigilode-preserved/20261214-continuation-exec}
DEP="$EXEC_ROOT/target_shared/measurement/deps"
MAP="$EXEC_ROOT/rlib_flags.json"
mkdir -p "$(dirname "$OUT")"

FLAGS=()
while IFS= read -r line; do
  FLAGS+=("$line")
done < <(python3 -B - "$MAP" "$@" <<'PY'
import json, sys
doc = json.loads(open(sys.argv[1]).read())
m = doc.get("rlibs", doc)
base = ["serde", "serde_json", "rodas5p_core", "rodas5p_krylov", "rodas5p_integrators", "rodas5p_fair_ab", "vigilode", "vigilode_coupled", "sha2", "hex", "faer"]
for x in sys.argv[2:]:
    if x not in base:
        base.append(x)
for k in base:
    if k in m:
        print("--extern")
        print(f"{k}={m[k]}")
PY
)

exec rustc --edition=2024 -C opt-level=3 -C panic=abort -L "dependency=$DEP" "${FLAGS[@]}" "$SRC" -o "$OUT"
