# N05 reproduction
Use the published payload or final closeout and original Cargo.lock/rust-toolchain.toml. Preserve prior evidence directories.
- python3 research/vigilode_v03/N05/exact_dual.py /tmp/vigilode-n05-exact-reproduction.json
- python3 research/vigilode_v03/N05/run_dual.py reproduce_new (uses recorded preserved offline vendor and external Cargo target).
- Equivalent tests: bash tools/cargo-offline.sh --vendor-dir /absolute/path/to/verified/vendor test --frozen -p rodas5p-integrators --profile measurement -j 2 --test frg_stage_dual --test frg_stage_enclosure --test frg_guard_contract -- --test-threads=1 --nocapture
- python3 tools/validate_vigilode_v03_plan.py (structural validation only).
The original rational handoff and represented binary64 input are distinct. Exact rational oracle is independent full block solve, not a copy of the Rust triangular dual implementation. Output reference bounds are downward/upward converted. Never overwrite recorded input hashes. The Git bundle is incremental and requires base 0b8aa6843bdbf7d398facbd49730b936aaa068a7; see backup RESTORE.md.
