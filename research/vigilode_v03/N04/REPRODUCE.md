# Reproduction
Use the published payload/closeout commit and original Cargo.lock/rust-toolchain.toml. Do not overwrite evidence directories.
- python3 research/vigilode_v03/N04/exact_guard.py /tmp/vigilode-n04-exact-new.json
- python3 research/vigilode_v03/N04/run_guard.py reproduce_new (requires recorded local offline vendor and external target path; this runner creates a new directory and records exact args, limits, source hashes, stdout/stderr).
- Cargo equivalent: bash tools/cargo-offline.sh --vendor-dir /absolute/path/to/verified/vendor test --frozen -p rodas5p-integrators --profile measurement -j 2 --test frg_guard_contract --test frg_stage_enclosure -- --test-threads=1 --nocapture
- python3 tools/validate_vigilode_v03_plan.py (structure, not numerical evidence).
The authoritative executed record is attempt02/EXECUTION.json. Reproducible exact assertions: 22. Rust suites: 14 N04 and 14 N03 tests. The one initial run is preserved separately. No full integration performance benchmark. For recovery use the external backup RESTORE.md, require the base commit for incremental bundle.
