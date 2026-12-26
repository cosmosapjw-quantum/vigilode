#!/usr/bin/env bash
# Audit 2026-12-21: the same mass-form survey on scratch copies of earlier revisions (control).
set -u
export PATH=$HOME/.cargo/bin:$PATH
export RUSTUP_TOOLCHAIN=stable CARGO_TARGET_DIR=/tmp/audit_target2 CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 CARGO_NET_OFFLINE=true
O=/tmp/audit_tmp/bis; L=$O/progress6.log
echo "start $(date -Is)" > $L
for rev in "$@"; do
  d=/tmp/bis_src/$rev
  cp $PROBES/audit_mass_survey.rs $PROBES/audit_facade_robertson.rs $d/crates/vigilode/examples/
  find $d/crates -name '*.rs' -exec touch {} +
  ( cd "$d" && cargo build --locked --offline -p vigilode --release --example audit_mass_survey --example audit_facade_robertson > $O/$rev.survey_build.log 2>&1 )
  echo "$rev build exit=$? $(date -Is)" >> $L
  cp /tmp/audit_target2/release/examples/audit_mass_survey $O/audit_mass_survey.$rev.bin 2>/dev/null
  ( cd "$d" && timeout 2400 /tmp/audit_target2/release/examples/audit_mass_survey > $O/$rev.survey.jsonl 2> $O/$rev.survey.err )
  echo "$rev survey exit=$? lines=$(wc -l < $O/$rev.survey.jsonl) $(date -Is)" >> $L
  ( cd "$d" && timeout 600 /tmp/audit_target2/release/examples/audit_facade_robertson > $O/$rev.facade.log 2>&1 )
  echo "$rev facade exit=$? lines=$(grep -c AUDITF $O/$rev.facade.log) $(date -Is)" >> $L
done
echo DONE >> $L
