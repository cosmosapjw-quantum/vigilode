#!/usr/bin/env bash
# UC-S1 measurement: one process pinned to one core; a size starts when the one-minute load is below 2.
# Usage: run.sh <executable> <output dir>
set -euo pipefail
exe=$1 out=$2
for spec in "16 32 5" "32 64 5" "64 128 3" "96 192 1"; do
  read -r nt np runs <<<"$spec"
  until awk '{exit !($1 < 2.0)}' /proc/loadavg; do sleep 20; done
  echo "$(date -Is) ${nt}x${np} load=$(cut -d' ' -f1-3 /proc/loadavg)" >>"$out/RUN_LOG.txt"
  taskset -c 4 timeout 1500 "$exe" "$nt" "$np" "$runs" >"$out/UC_S1_${nt}x${np}.jsonl" || echo "${nt}x${np} exit $?" >>"$out/RUN_LOG.txt"
  echo "$(date -Is) done load=$(cut -d' ' -f1-3 /proc/loadavg)" >>"$out/RUN_LOG.txt"
done
