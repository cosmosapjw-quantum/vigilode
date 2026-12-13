#!/usr/bin/env bash
# From the RC-EXTENT repo root, with both parent commits available.
set -euo pipefail
unset PYTHONOPTIMIZE
P=${1:?new external absolute path}
[[ $P = /* && ! -e $P ]] || exit 2
mkdir -- "$P"
R=research/vigilode_release/20261213_rc_extent
O=research/vigilode_release/20261213_rc_safe_mass
M=crates/rodas5p-integrators/src/stage_clients/mass_dense.rs
B=crates/vigilode/src/mass_scaling.rs
base=da25e5cd1074b33acbf15836cc41cfa9618d7412
guard=928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8
export R O P M CARGO_BUILD_JOBS=4 CARGO_NET_OFFLINE=true RUST_TEST_THREADS=1
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1
root=$PWD
bash "$R/check.sh" >"$P/input-check.log"
sources=('crates/*/src/*' 'crates/*/Cargo.toml' 'crates/*/build.rs'
         crates/vigilode/examples/rc_repair_scaled_dae.rs .cargo Cargo.toml Cargo.lock
         rust-toolchain.toml fixtures/rodas5p_coefficients_snapshot.json README.md LICENSE)
for arm in guard base; do
  mkdir "$P/$arm"
  git archive "${!arm}" -- "${sources[@]}" | tar -x -C "$P/$arm"
  (cd "$P/$arm"
   CARGO_TARGET_DIR="$PWD/target" timeout 600 cargo build --locked --offline --profile measurement \
     -p vigilode --example rc_repair_scaled_dae --message-format=json > build.jsonl 2>build.log)
done
bash "$R/reference.sh"
bash "$R/link.sh" "$P/base" measurement "$R/mask.rs" mask
timeout 150 "$P/base/mask-measurement" >"$P/base/mask.jsonl"
bash "$R/link.sh" "$P/base" measurement "$R/boundary.rs" boundary
timeout 150 "$P/base/boundary-measurement" >"$P/base/boundary.jsonl"
for arm in span strict final; do
  lab="$P/lab-$arm"
  mkdir "$lab"
  git archive "$base" -- "${sources[@]}" "$O/run_matrix.rs" "$O/run_adversarial.rs" | tar -x -C "$lab"
  mkdir -p "$lab/$R"
  cp "$R"/*.rs "$R"/*.sh "$lab/$R/"
  if [[ $arm == final ]]; then
    cp "$M" "$lab/$M"
    cp "$B" "$lab/$B"
  else
    gzip -dc "$R/$arm.patch.gz" | (cd "$lab" && git apply --no-index -)
  fi
  (cd "$lab" && bash "$R/phase.sh" "$arm")
  for name in adv matrix mask; do
    gzip -dc "$R/raw/$arm-$name.jsonl.gz" | cmp - "$P/$arm/$name.jsonl"
  done
  if [[ $arm != span ]]; then
    bash "$R/link.sh" "$P" measurement "$R/boundary.rs" "$arm-boundary"
    timeout 150 "$P/$arm-boundary-measurement" >"$P/$arm/boundary.jsonl"
    gzip -dc "$R/raw/$arm-boundary.jsonl.gz" | cmp - "$P/$arm/boundary.jsonl"
  fi
done
for name in producer; do
  bash "$R/link.sh" "$P" measurement "$R/$name.rs" "$name"
  timeout 150 "$P/$name-measurement" >"$P/final/$name.jsonl"
  gzip -dc "$R/raw/final-$name.jsonl.gz" | cmp - "$P/final/$name.jsonl"
done
for arm in final strict; do
  python3 -B "$R/timing.py" "$P" "$arm" >"$P/timing-$arm.log"
done
bash "$R/collect.sh" "$P/out"
cp "$R/verify.py" "$P/out/"
# The verifier resolves its historical reference from its own parent.
mkdir -p "$P/20261213_rc_safe_mass/raw"
cp "$O/raw/"{adversarial,matrix}-measurement.jsonl.gz "$P/20261213_rc_safe_mass/raw/"
python3 -B "$P/out/verify.py" >"$P/out/RESULT.json"
export CARGO_TARGET_DIR="$P/target"
bash "$R/regression.sh" >"$P/final/suite.log"
for log in apis core ast libtest fmt clippy golden; do test "$(cat "$P/final/$log.rc")" = 0; done
bash "$R/debug.sh" >"$P/final/debug.log"
echo "Replayed. Compare $P/out/RESULT.json to the original by field. Release remains HOLD."
