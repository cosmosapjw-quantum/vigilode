#!/usr/bin/env bash
set -euo pipefail
R=research/vigilode_release/20261213_rc_production_dag
P=${P:?isolated output}
export PYTHONDONTWRITEBYTECODE=1 PYTHONPATH="$PWD/tools/mathharness_vigilode"
run="$P/run"
mkdir "$P/jobs"
python3 -B "$R/generate.py" "$run"
split -l 128 -a 3 -d "$run/queue.jsonl" "$P/jobs/s"
for f in "$P"/jobs/s???; do timeout 150 "$P/native" < "$f" > "$f.out"; done
cat "$P"/jobs/s???.out > "$run/native.jsonl"
test "$(wc -l < "$run/native.jsonl")" = 5728
"$CARGO_TARGET_DIR/measurement/examples/rdi_h1" --coefficients > "$run/coefficients.json"
python3 -B -m mathharness_vigilode rdi-audit --native-binary "$CARGO_TARGET_DIR/measurement/examples/rdi_h1" >"$run/rdi.json"
wc -l "$run/native.jsonl"
split -l 192 -a 3 -d "$run/cross.jsonl" "$P/jobs/c"
for f in "$P"/jobs/c???; do timeout 150 "$P/native" < "$f" > "$f.out"; done
cat "$P"/jobs/c???.out > "$run/interaction.jsonl"
test "$(wc -l < "$run/interaction.jsonl")" = 15636
wc -l "$run/interaction.jsonl"
