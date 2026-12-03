# Reproduce P1
Use a clean isolated checkout of primary execution commit
3b69405298c6f7265cb4430fdee9326248b132d2 for primary native data. The
focused stencil recheck is at 634a51021b97a8f0434ddb66d95a9ec964578b74.
Original and stencil executable bytes are preserved separately. Existing
vendor: /home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor.
Rust 1.94.1; profile measurement; separate CARGO_TARGET_DIR. Use
bash tools/cargo-offline.sh --vendor-dir "$vendor" build --frozen --profile measurement -j4 -p vigilode --example rdi_p1
and rustc --edition 2024 --test crates/vigilode/examples/rdi_p1/probe_tests.rs -o /tmp/rdi-p1-probe-test-20261203; run the test binary with --test-threads=1.
Python exact.py and run.py (original commit), then focused stencil binary
rdi_p1 IMEX-5 --audit-stencil under CPU0, 8 GiB, 120s caps, then analyze.py
at final commit with original RUNS.jsonl and matching STENCIL_RECHECK.json.
The primary runner writes input pre/post hashes. Run in disposable checkout
to avoid modifying published evidence. Read raw/initial analyses separately.
Reproducibility: deterministic values and counts, not timing/absolute paths.
