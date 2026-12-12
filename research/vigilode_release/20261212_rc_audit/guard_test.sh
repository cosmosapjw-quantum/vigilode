set -eu
export R=$(realpath "$R") P CARGO_TARGET_DIR="$P/guard-target" CARGO_BUILD_JOBS=3 RAYON_NUM_THREADS=1 RUST_TEST_THREADS=1
D="$P/guard"
test ! -e "$D"
mkdir "$D"
cp -r crates Cargo.toml Cargo.lock rust-toolchain.toml .cargo fixtures "$D"/
cd "$D"
git apply --check "$R/guard.patch"
git apply "$R/guard.patch"
sha256sum crates/rodas5p-integrators/src/stage_clients/mass_dense.rs
timeout 600 cargo test --locked --offline -p vigilode --test epoch_v3_mass_default_witness --test mass_fast_contracts -- --test-threads=1
bash "$R/redgreen.sh" guard
bash "$R/probe.sh" range guard
bash "$R/probe.sh" path guard
cp "$P/path-guard.stderr" "$R/path-guard.log"
timeout 300 cargo test --locked --offline -p rodas5p-integrators --test mass_dense_alloc_contracts --test mass_fast_client_contracts --test mass_banded_sparse_client_contracts -- --test-threads=1 --skip mass_dense_zero_alloc_and_bit_identity_above_64
