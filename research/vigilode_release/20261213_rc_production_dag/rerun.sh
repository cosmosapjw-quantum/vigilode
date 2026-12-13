#!/usr/bin/env bash
# Run from the root of this frozen research checkout. New external directory only.
set -euo pipefail
unset PYTHONOPTIMIZE
P=${1:?absolute new path}
[[ "$P" == /* && ! -e "$P" && ! -L "$P" ]] || exit 2
[[ "$(realpath -m "$P")/" != "$PWD/"* ]] || exit 2
mkdir "$P"
R=research/vigilode_release/20261213_rc_production_dag
O=research/vigilode_release/20261213_rc_mass_cost
M=crates/rodas5p-integrators/src/stage_clients/mass_dense.rs
export P CARGO_TARGET_DIR="$P/target" CARGO_NET_OFFLINE=true CARGO_BUILD_JOBS=4 RUST_TEST_THREADS=1
export OPENBLAS_NUM_THREADS=1 MKL_NUM_THREADS=1 OMP_NUM_THREADS=1 RAYON_NUM_THREADS=1
bash "$O/check.sh" >"$P/input.log"
python3 -B "$R/audit_parent.py" |cmp - "$R/AUDIT.json"
mkdir "$P/analysis" "$P/lab"
timeout 600 cargo build --locked --offline --profile measurement -p vigilode --example rdi_h1 --message-format=json >"$P/build.jsonl" 2>"$P/build.log"
bash "$R/build.sh"
bash "$R/sweep.sh" >"$P/sweep.log"
bash "$R/physical.sh"
python3 -B "$R/analyze.py" "$P/run" "$P/analysis"
python3 -B "$R/refine.py" "$P" --run >"$P/analysis/REFINED.json"
python3 -B "$R/diagnostic.py" "$P" --time >"$P/analysis/DIAGNOSTIC.json"
timeout 600 cargo test --locked --offline -p vigilode --test mass_cost_contracts --test mass_residual_extent --test mass_safe_regression -- --test-threads=1 >"$P/regression.log" 2>&1
# Copy development sources only. This injection does not modify the checkout.
tar cf - .cargo Cargo.toml Cargo.lock LICENSE README.md rust-toolchain.toml crates/*/src crates/*/Cargo.toml $(find crates -mindepth 2 -maxdepth 2 -name build.rs) fixtures/rodas5p_coefficients_snapshot.json crates/rodas5p-integrators/tests/support/a02_packet_counter_contract.rs | tar xf - -C "$P/lab"
cat "$R/private_checks.rs" >>"$P/lab/$M"
(cd "$P/lab" && timeout 600 cargo test --locked --offline -p rodas5p-integrators --lib rc_production_checks -- --test-threads=1) >"$P/private2.log" 2>&1
grep -q '5 passed; 0 failed' "$P/private2.log"
python3 -B - "$P/regression.log" <<'PY_COUNT'
import re,sys
results=re.findall(r'test result: ok. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out',open(sys.argv[1]).read())
if sorted(map(int,results))!=[4,6,8]:raise ValueError(results)
PY_COUNT
grep 'test result:' "$P/regression.log" "$P/private2.log"
for name in RESEARCH REFINED; do cmp "$P/analysis/$name.json" "$R/$name.json"; done
echo "Replay complete. Diagnostic times are new observations. HOLD."
