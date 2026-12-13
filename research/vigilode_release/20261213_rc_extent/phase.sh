set -euo pipefail
tag=$1
D="$P/$tag"
mkdir -p "$D"
export CARGO_TARGET_DIR="$P/target"
timeout 600 cargo build --locked --offline --profile measurement -p vigilode --example rc_repair_scaled_dae --message-format=json >"$D/build.jsonl" 2>"$D/build.log"
for pair in "mask mask" "cost cost" "matrix matrix" "adversarial adv"; do
 read -r stem name <<< "$pair"
 src=$R/$stem.rs
 [[ -f "$src" ]] || src=$O/run_$stem.rs
 bash "$R/link.sh" "$P" measurement "$src" "$tag-$name" >>"$D/link.log" 2>&1
 if [[ $name == cost ]]; then
   WITNESS="$D/pilot.bits" timeout 150 "$P/$tag-$name-measurement" candidate_a 64 0 >"$D/pilot.json" 2>"$D/pilot.err" || { rc=$?; echo "$rc" >"$D/pilot.failure"; exit "$rc"; }
 else
   timeout 150 "$P/$tag-$name-measurement" >"$D/$name.jsonl" 2>"$D/$name.err" || { rc=$?; echo "$rc" >"$D/$name.failure"; exit "$rc"; }
 fi
done
echo 0 >"$D/phase.rc"
