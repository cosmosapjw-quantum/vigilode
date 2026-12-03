#!/usr/bin/env bash
set -euo pipefail

WT=/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203
OUT="$WT/research/vigilode_rdi/external_adversarial_20261204"
RES="$OUT/results"
TMP=/tmp/rdi_external_adversarial_20261204
PY_BIN="$TMP/py_venv/bin/python"

export PYTHONDONTWRITEBYTECODE=1
export RAYON_NUM_THREADS=1
export OMP_NUM_THREADS=1
export OPENBLAS_NUM_THREADS=1
export MKL_NUM_THREADS=1
export NUMEXPR_NUM_THREADS=1
export JULIA_NUM_THREADS=1
export XLA_FLAGS="--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1"

snapshot_host() {
  python3 -B - "$1" <<'PY'
import datetime, json, os, pathlib, subprocess, sys
phase = sys.argv[1]
load1, load5, load15 = os.getloadavg()
def cmd(c):
    try:
        return subprocess.check_output(c, text=True, stderr=subprocess.DEVNULL).strip()
    except Exception:
        return ""
snap = {
    "phase": phase,
    "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
    "loadavg": [load1, load5, load15],
    "nproc": os.cpu_count(),
    "pinned_core": 0,
    "top_cpu_processes": cmd(["bash", "-lc", "ps -eo pid,pcpu,pmem,psr,comm --sort=-pcpu | head -n 10"]).splitlines(),
    "cpu0_freq_khz": pathlib.Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").read_text().strip()
        if pathlib.Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").exists() else None,
}
print(json.dumps(snap))
PY
}

# Verify Stages [1/7]..[6/7] are already present and complete
test -s "$RES/rust_native.jsonl"
test -s "$RES/c_sundials.jsonl"
test -s "$RES/c_alloc_audit.json"
test -s "$RES/fortran.jsonl"
test -s "$RES/fortran_alloc_audit.json"
test -s "$RES/julia_sciml.jsonl"

PRE_SNAP=$(snapshot_host "pre_python_resume")
echo "[$(date -Is)] [7/7] Resuming Python SciPy + JAX/Diffrax (H08..ADV-4) with subprocess wall_cap guard"
taskset -c 0 "$PY_BIN" -B "$OUT/harnesses/rdi_python_bench.py" \
  --out "$RES/python.jsonl" --wall-cap 8.0 --resume

POST_SNAP=$(snapshot_host "post_campaign")

python3 -B - "$OUT/HOST_CONTENTION.json" "$PRE_SNAP" "$POST_SNAP" <<'PY'
import json, pathlib, sys
out_path, pre_s, post_s = sys.argv[1], sys.argv[2], sys.argv[3]
doc = {
    "timing_authority": "diagnostic_only",
    "affinity": "taskset -c 0",
    "campaign_note": "Sequential Core-0 single-thread campaign across all 5 ecosystems: Stages [1/7]..[3/7] (Rust VigilODE 8 arms, C SUNDIALS 6 arms + malloc audit), Stages [4/7]..[6/7] (Fortran 4 lineages 7 arms + malloc audit, Julia SciML 7 arms), and Stage [7/7] (Python SciPy 3 arms + JAX/Diffrax 3 arms with subprocess wall_cap guard).",
    "thread_env": {
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "JULIA_NUM_THREADS": "1",
        "XLA_FLAGS": "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1",
    },
    "pre_campaign": json.loads(pre_s),
    "post_campaign": json.loads(post_s),
}
pathlib.Path(out_path).write_text(json.dumps(doc, indent=2) + "\n", encoding="utf-8")
PY

echo "[$(date -Is)] Running dual-lens aggregator & Korean report generator"
python3 -B "$OUT/harnesses/aggregate_and_report.py"
echo "[$(date -Is)] ALL 5 ECOSYSTEMS + AGGREGATION COMPLETE"
