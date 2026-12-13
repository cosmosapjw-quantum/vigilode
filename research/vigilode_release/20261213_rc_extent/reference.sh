set -euo pipefail
for label in guard base; do
 D=$P/$label
 flags=()
 if [[ "$label" == guard ]]; then flags+=(--cfg guard_baseline); fi
 for name in cost matrix adversarial; do
    src=$O/run_$name.rs
    if [[ "$name" == cost ]]; then src=$R/cost.rs; fi
    bash "$R/link.sh" "$D" measurement "$src" "$name" "${flags[@]}" >>"$D/link.log" 2>&1
    if [[ "$name" == cost ]]; then
        WITNESS="$D/pilot.bits" timeout 150 "$D/$name-measurement" "$label" 64 0 >"$D/pilot.json" 2>"$D/pilot.err"
    else
        timeout 150 "$D/$name-measurement" >"$D/$name.jsonl" 2>"$D/$name.err"
    fi
 done
 echo 0 >"$D/reference.rc"
done
