#!/usr/bin/env bash
set -euo pipefail
: "${CARGO_TARGET_DIR:?set isolated target}"
dir=crates/rodas5p-integrators/tests
dst="$dir/convergence_endpoint.rs"
(set -C; sed '/for (a, b) in reference.0.iter().zip(\&run.0) {/a\        eprintln!("observed={b:e} expected={a:e} bound={:e}",1.0e-9 * a.abs().max(1.0e-6));' "$dir/mass_fast_client_contracts.rs" > "$dst")
sha=$(sha256sum "$dst")
trap 'if [[ "$(sha256sum "$dst")" == "$sha" ]]; then rm -- "$dst"; fi' EXIT
cargo test --locked --offline -p rodas5p-integrators --test convergence_endpoint nonsingular_diagonal_mass_matches_the_equivalent_ode -- --exact --nocapture
