#!/usr/bin/env bash
set -euo pipefail
R=research/vigilode_release/20261213_rc_production_dag
: "${P:?new output directory}" "${CARGO_TARGET_DIR:?dedicated target}"
dep="$CARGO_TARGET_DIR/measurement/deps"
flags=()
for lib in serde serde_json rodas5p_core rodas5p_integrators rodas5p_krylov; do
  f=("$dep/lib$lib"-*.rlib)
  [[ ${#f[@]} -eq 1 && -f ${f[0]} ]] || exit 2
  flags+=(--extern "$lib=${f[0]}")
done
rustc --edition=2024 -C opt-level=3 -C panic=abort -L "dependency=$dep" "${flags[@]}" "$R/native.rs" -o "$P/native"
sha256sum "$P/native" "$CARGO_TARGET_DIR/measurement/examples/rdi_h1" "$dep"/lib{serde,serde_json,rodas5p_core,rodas5p_integrators,rodas5p_krylov}-*.rlib >"$P/native.sha256"
