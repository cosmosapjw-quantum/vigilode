#!/usr/bin/env bash
# Execute in an extracted source archive with cached locked dependencies.
set -euo pipefail
R=research/vigilode_release/20261212_rc_repair
export RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1
export CARGO_BUILD_JOBS=4 CARGO_INCREMENTAL=0 RUSTC_WRAPPER= RUSTC_WORKSPACE_WRAPPER=
: "${CARGO_TARGET_DIR:?Set a fresh target for the restored source}"
scratch=$1
mkdir "$scratch"
python3 -B "$R/test_verify_evidence.py"
python3 -B "$R/verify_range.py" "$R/raw" >"$scratch/replayed_summary.json"
cmp "$scratch/replayed_summary.json" "$R/RANGE_RESULT.json"
timeout --kill-after=5 600 cargo +1.94.1 test --locked --offline --test mass_range_regression \
    -p vigilode --no-run --message-format=json >"$scratch/test-build.jsonl" 2>"$scratch/test-build.stderr"
test_exe=$(jq -rs '[.[] | select(.reason=="compiler-artifact" and .target.name=="mass_range_regression")][0].executable' "$scratch/test-build.jsonl")
sha256sum "$test_exe" >"$scratch/test-binary.sha256"
/usr/bin/time -v -o "$scratch/test.resources" timeout --kill-after=5 150 "$test_exe" --test-threads=1 >"$scratch/test.stdout" 2>"$scratch/test.stderr"
timeout --kill-after=5 600 cargo +1.94.1 build --locked --offline --example rc_repair_range \
    -p vigilode --message-format=json >"$scratch/probe-build.jsonl" 2>"$scratch/probe-build.stderr"
probe_exe=$(jq -rs '[.[] | select(.reason=="compiler-artifact" and .target.name=="rc_repair_range")][0].executable' "$scratch/probe-build.jsonl")
sha256sum "$probe_exe" >"$scratch/probe-binary.sha256"
/usr/bin/time -v -o "$scratch/probe.resources" timeout --kill-after=5 150 "$probe_exe" >"$scratch/range.csv"
cmp "$scratch/range.csv" "$R/raw/live/guard/dev-rc_repair_range/stdout"
