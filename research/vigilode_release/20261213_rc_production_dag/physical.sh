#!/usr/bin/env bash
set -euo pipefail
R=research/vigilode_release/20261213_rc_production_dag
python3 -B "$R/physical.py" "$P"
dep="$CARGO_TARGET_DIR/measurement/deps"
flags=()
for lib in serde serde_json rodas5p_core rodas5p_integrators rodas5p_krylov;do
  f=("$dep/lib$lib"-*.rlib)
  [[ ${#f[@]} -eq 1 && -f ${f[0]} ]] || exit 2
  flags+=(--extern "$lib=${f[0]}")
done
rustc --edition=2024 -C opt-level=3 -C panic=abort -L "dependency=$dep" "${flags[@]}" "$P/physical.rs" -o "$P/physical"
sha256sum "$P/physical.rs" "$P/physical" >"$P/physical.sha256"
split -l 192 -a 3 -d "$P/run/physical_queue.jsonl" "$P/jobs/p"
for f in "$P"/jobs/p???;do timeout 150 "$P/physical" < "$f" > "$f.out";done
cat "$P"/jobs/p???.out > "$P/run/physical.jsonl"
test "$(wc -l < "$P/run/physical.jsonl")" = 31272
