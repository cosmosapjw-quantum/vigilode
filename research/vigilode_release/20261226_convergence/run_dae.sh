#!/usr/bin/env bash
set -euo pipefail
: "${CARGO_TARGET_DIR:?use an isolated target}"
D=research/vigilode_release/20261226_convergence
f=crates/vigilode/examples/convergence_dae.rs
(set -C; cat "$D/dae.rs" >"$f")
trap 'if cmp -s "$D/dae.rs" "$f"; then rm -- "$f"; fi' EXIT
cargo run --quiet --locked --offline -p vigilode --example convergence_dae
