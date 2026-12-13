#!/usr/bin/env bash
# Reconstruct frozen development data from raw measurements. No solver or timing run.
set -euo pipefail
unset PYTHONOPTIMIZE
export PYTHONDONTWRITEBYTECODE=1
R=research/vigilode_release/20261213_rc_production_dag
O=research/vigilode_release/20261213_rc_mass_cost
sha256sum -c --quiet "$R/INPUTS.sha256"
sha256sum -c --quiet "$R/OUTPUTS.sha256"
bash "$O/check.sh"
python3 -B "$R/audit_parent.py" | cmp - "$R/AUDIT.json"
python3 -B "$R/test_track.py"
python3 -B "$R/space.py" | cmp - "$R/SPACE.json"
D=$(mktemp -d)
trap 'rm -rf -- "$D"' EXIT
python3 -B "$R/generate.py" "$D/run"
python3 -B "$R/physical.py" "$D"
for q in native interaction physical refined diag; do
    gzip -dc "$R/raw/$q.jsonl.gz" > "$D/run/$q.jsonl"
done
for q in sources grammar; do
    gzip -dc "$R/raw/$q.jsonl.gz" | cmp - "$D/run/$q.jsonl"
done
cmp "$R/raw/selection.json" "$D/run/selection.json"
cp "$R"/raw/{rdi,coefficients}.json "$D/run"
python3 -B "$R/analyze.py" "$D/run" "$D/analysis"
for q in comparison g2; do
    gzip -dc "$R/raw/$q.jsonl.gz" | cmp - "$D/analysis/$q.jsonl"
done
cmp "$R/RESEARCH.json" "$D/analysis/RESEARCH.json"
python3 -B "$R/refine.py" "$D" | cmp - "$R/REFINED.json"
python3 -B "$R/diagnostic.py" "$D" | cmp - "$R/DIAGNOSTIC.json"
gzip -dc "$R/raw/replay_diag.jsonl.gz" > "$D/run/diag.jsonl"
python3 -B "$R/diagnostic.py" "$D" | cmp - "$R/REPLAY_DIAGNOSTIC.json"
echo 'Frozen development data verified. Production HOLD. No release authority.'
