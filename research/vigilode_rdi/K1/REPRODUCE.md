# Reproduce K1
Native source 091e6b70d4a6ab6db7b33df74e04b590cab0f5a3; binary sha256 7e6a7e1e43474da9829b316dc6b923f973c7534b5d9697d7808f19085b6d5a57.
Use isolated worktree, Rust 1.94.1, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-k1-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_k1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib current_w_projection::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_k1 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, run.py, analyze.py, timing.py from research/vigilode_rdi/K1.
Single-thread env, CPU0 and 8GiB/120s per process (run.py records argv
and pre/post source hashes). Use disposable checkout to avoid modifying
published evidence. Compare deterministic outputs/work, not timing fields.
