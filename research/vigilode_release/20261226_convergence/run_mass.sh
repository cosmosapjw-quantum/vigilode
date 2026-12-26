#!/usr/bin/env bash
# Run from repository root. Explicitly isolated Cargo target, archived development inputs.
set -euo pipefail
profile=${PROFILE:-dev}
case "$profile" in
    dev) bin=debug ;;
    measurement) bin=measurement ;;
    *) echo "use dev or measurement" >&2; exit 2 ;;
esac
: "${CARGO_TARGET_DIR:?set an isolated absolute path}"
OUT="${1:?new output directory}"
mkdir "$OUT"
A=research/local_exec_audit_20261221
export CARGO_INCREMENTAL=0 CARGO_NET_OFFLINE=true
# Cargo tracks examples and dev-dependencies. Refuse pre-existing files.
src=crates/vigilode/examples
files=()
cleanup() {
    for f in "${files[@]}"; do
      if cmp -s "$A/probes/${f##*/}" "$f"; then rm -- "$f"; fi
    done
}
trap cleanup EXIT
for probe in audit_mass_survey audit_mass_defaults audit_mass_probe; do
    dest="$src/$probe.rs"
    ( set -o noclobber; cat "$A/probes/$probe.rs" >"$dest" )
    files+=("$dest")
done
cargo build --profile "$profile" --locked --offline -p vigilode --example audit_mass_survey --example audit_mass_defaults --example audit_mass_probe
for probe in audit_mass_survey audit_mass_defaults audit_mass_probe; do
    exe="$CARGO_TARGET_DIR/$bin/examples/$probe"
    sha256sum "$exe" |cut -d' ' -f1 > "$OUT/$probe.sha256"
    timeout 450 "$exe" > "$OUT/$probe.txt"
    wc -l "$OUT/$probe.txt"
done
