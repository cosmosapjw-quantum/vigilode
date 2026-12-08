#!/usr/bin/env bash
# Independent re-run of the referee-exec branch (audit of 2026-12-08). Receipts in .work/audit_*.
set -u
cd /home/cosmosapjw/claude-science
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=1 RAYON_NUM_THREADS=1 CARGO_NET_OFFLINE=true
L=.work/audit_progress.log
echo "start $(date -Is) load=$(cut -d' ' -f1-3 /proc/loadavg)" > $L
git fetch -q origin research/vigilode-referee-exec-20261207 && git checkout -q -B research/vigilode-referee-exec-20261207 FETCH_HEAD
echo "head $(git rev-parse HEAD)" >> $L
rustc --version >> $L
python3 -B research/referee_exec_20261207/verify_run.py > .work/audit_exec_verify.json 2>&1; echo "exec_verify exit=$? $(date -Is)" >> $L
python3 -B research/referee_loop_20261207/verify_run.py > .work/audit_loop_verify.json 2>&1; echo "loop_verify exit=$? $(date -Is)" >> $L
for c in vigilode rodas5p-krylov rodas5p-integrators; do
  nice -n 10 cargo clippy --locked -p $c --all-targets --release --no-deps -- -D warnings > .work/audit_clippy_$c.log 2>&1; echo "clippy $c exit=$? errors=$(grep -c '^error' .work/audit_clippy_$c.log) $(date -Is)" >> $L
  cargo fmt -p $c -- --check > .work/audit_fmt_$c.log 2>&1; echo "fmt $c exit=$? $(date -Is)" >> $L
done
nice -n 10 python3 -B research/referee_exec_20261207/scripts/run_labeled_suite.py --output .work/audit_suite_receipt.json > .work/audit_suite.log 2>&1; echo "suite exit=$? $(date -Is) load=$(cut -d' ' -f1-3 /proc/loadavg)" >> $L
echo DONE >> $L
