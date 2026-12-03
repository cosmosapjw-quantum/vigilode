# T2 reproduction

Run from an isolated checkout of the T2 evidence branch, using the pinned
Rust 1.94.1, Cargo.lock, existing vendored/offline dependencies, Python
environment and the same measurement profile. Source identities in
SOURCE_PINS.json, environment in BUILD_ENV.txt. Use a disposable output
checkout because scripts regenerate raw outputs. Set
CARGO_TARGET_DIR=/home/cosmosapjw/.cargo-targets/vigilode-rdi-t2-20261203
(or your own isolated target path). No dependency installation is required
on the recorded machine.

    python3 research/vigilode_rdi/T2/theory.py
    cargo build --offline --locked --profile measurement -j 4 -p vigilode --example rdi_t2
    cargo test --offline --locked --profile measurement -j 4 -p vigilode --example rdi_t2 -- --test-threads=1
    python3 research/vigilode_rdi/T2/run.py
    python3 research/vigilode_rdi/T2/analyze.py
    python3 research/vigilode_rdi/T2/timing.py

Existing local vendor config was used. The native runner imposes CPU0,
8 GiB address-space cap, 120s per process and 240s campaign cap, one
thread per math library. Execution receipt records exact binary digest
and source HEAD. Compare deterministic numeric/status/work fields,
not wall/process time or absolute argv paths. The backup includes the
actual binary and restored representative outputs. No new holdout.
MathHarness regression log is retained; the test command is recorded
in its original log or execution receipt. The failed first analyzer log
is intentionally preserved; final analysis.exit is zero.
