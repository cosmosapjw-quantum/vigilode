# Reproduction
Primary native source 8a87e9b337df92eada4aecb7282ff6dec3e5bcb6.
Use isolated checkout, Rust 1.94.1, existing vendor and Cargo.lock.
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-p2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_p2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_p2 -- --test-threads=1
Run executable --diagnostic affine2 and --diagnostic nonnormal2 under CPU0,
8 GiB address-space, 120s; save DIAG_*.json. Python oracle.py, run.py,
analyze.py and timing.py in research/vigilode_rdi/P2. Single-thread env.
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
run.py records actual pre/post inputs, executable hash, command and statuses.
Use disposable checkout: scripts regenerate outputs. Compare deterministic
numerical/status/work fields, not wall/process time or absolute paths.
