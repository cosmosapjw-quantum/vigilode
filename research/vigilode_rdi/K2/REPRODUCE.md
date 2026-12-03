# Reproduce K2
Original native execution source e4e3799528f41d2daf0f2837e5141e78129497d2; executable SHA256
405393aa9288a70268e3618d5a97821ae7caca07bc6521937f783b3806ba9914. Test-only repair 2e7de80d0909f4da161cc1b3eb7349dc71e9a912. In isolated checkout
with existing vendor and Cargo.lock, Rust 1.94.1:
export CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-k2-20261203
vendor=/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_k2
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib rdi_bordered_imex::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p rodas5p-integrators --lib current_w_projection::tests -- --test-threads=1
bash tools/cargo-offline.sh --vendor-dir "$vendor" test --frozen --profile measurement -j4 -p vigilode --example rdi_k2 -- --test-threads=1
PYTHONPATH=tools/mathharness_vigilode python3 -m unittest discover -s tools/mathharness_vigilode/tests -v
Python exact.py, run.py, analyze.py, timing.py in research/vigilode_rdi/K2.
run.py records actual pre/post source hashes and argv; 8GiB/120s per
process, campaign cap 300s, CPU0 and single-thread environment.
Use disposable checkout; scripts regenerate evidence. For original native
execution checkout exact source; test-only correction has no compiled
non-test change. Compare numerical/status/work fields not timing/RSS.
