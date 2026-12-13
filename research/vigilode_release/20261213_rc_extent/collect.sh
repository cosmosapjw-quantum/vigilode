#!/usr/bin/env bash
set -euo pipefail
out=${1:?new packet directory}
mkdir -p "$out/raw"
pack() { gzip -n -c "$P/$1" > "$out/raw/$2.gz"; }
for a in guard base span strict final; do
    pack "$a/matrix.jsonl" "$a-matrix.jsonl"
    if [[ $a == base || $a == guard ]]; then stem=adversarial; else stem=adv; fi
    pack "$a/$stem.jsonl" "$a-adv.jsonl"
    if [[ $a != guard ]]; then pack "$a/mask.jsonl" "$a-mask.jsonl"; fi
    if [[ $a == base || $a == strict || $a == final ]]; then pack "$a/boundary.jsonl" "$a-boundary.jsonl"; fi
done
for a in strict final; do pack "$a-timing.jsonl" "$a-timing.jsonl"; done
pack final/producer.jsonl final-producer.jsonl
for n in 64 65 180; do pack "witness-$n.bits" "witness-$n.bits"; done
