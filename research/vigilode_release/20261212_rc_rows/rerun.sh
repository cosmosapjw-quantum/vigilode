#!/usr/bin/env bash
# From repo root. Provide one new external path. Single Cargo owner. No network.
set -euo pipefail
R=research/vigilode_release/20261212_rc_rows
O=research/vigilode_release/20261212_rc_repair
P=${1:?absolute path to new output directory}
[[ $P == /* && ! -e $P ]]
mkdir -- "$P"
export P R O CARGO_TARGET_DIR="$P/target" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=4
export RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1
rustc -Vv > "$P/toolchain.txt"
sha256sum -c "$R/INPUTS.sha256" > "$P/inputs.log"
timeout 600 cargo test --locked --offline -p vigilode --test mass_range_regression \
  --test mass_fast_contracts --test epoch_v3_mass_default_witness -- --test-threads=1 > "$P/check.log" 2>&1
timeout 600 cargo build --locked --offline --profile measurement -p vigilode \
  --example rc_repair_scaled_dae --message-format=json > "$P/buildmeta.jsonl" 2> "$P/build.log"
timeout 150 "$P/target/measurement/examples/rc_repair_scaled_dae" > "$P/local_dae.jsonl"
cmp "$P/local_dae.jsonl" "$R/raw/local_dae.jsonl"
for tag in measurement debug; do
  for name in tiny rows; do
    bash "$R/probe.sh" "$tag" "$name" > "$P/$name-$tag.sha"
  done
  bash "$R/stage.sh" "$tag" > "$P/stage-$tag.sha"
  for pair in "tiny csv csv" "rows csv jsonl" "stage jsonl jsonl"; do
    read -r name tmp ext <<< "$pair"
    gzip -dc "$R/raw/$name-$tag.$ext.gz" | cmp - "$P/$name-$tag.$tmp"
  done
done
bash "$R/check.sh" > "$P/check-replay.log"
echo "Exact replay matched. Known guard failures preserved. Release HOLD."
