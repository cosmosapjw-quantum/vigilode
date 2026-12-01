#!/usr/bin/env bash
# UC-W1 gate runs: one process pinned to one core; a size starts only when the one-minute load is below 2.
# Usage: run_gate.sh <executable> <output dir>
set -euo pipefail
exe=$1 out=$2
for spec in "2 96 5" "2 160 5" "3 20 3" "3 24 3"; do
  read -r dim m runs <<<"$spec"
  until awk '{exit !($1 < 2.0)}' /proc/loadavg; do sleep 20; done
  echo "$(date -Is) ${dim}D m=$m load=$(cut -d' ' -f1-3 /proc/loadavg)" >>"$out/RUN_LOG.txt"
  taskset -c 4 "$exe" "$dim" "$m" "$runs" >"$out/UC_W1_${dim}D_${m}.jsonl"
  echo "$(date -Is) done load=$(cut -d' ' -f1-3 /proc/loadavg)" >>"$out/RUN_LOG.txt"
done
