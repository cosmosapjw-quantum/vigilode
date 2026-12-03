#!/usr/bin/env bash
set -euo pipefail

WT=/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203
OUT="$WT/research/vigilode_rdi/external_adversarial_20261204"
RES="$OUT/results"
TMP=/tmp/rdi_external_adversarial_20261204
JULIA_BIN=/home/cosmosapjw/.juliaup/bin/julia
PY_BIN="$TMP/py_venv/bin/python"

mkdir -p "$RES"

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

PRE_SNAP=$(snapshot_host "pre_campaign")
echo "[$(date -Is)] Starting sequential Core-0 5-ecosystem adversarial benchmark campaign"

echo "[$(date -Is)] [1/7] Rust VigilODE native warm retiming (8 arms, 20 cases)"
taskset -c 0 python3 -B "$OUT/harnesses/run_rust_native_warm.py" \
  --out "$RES/rust_native.jsonl" --wall-cap 8.0

echo "[$(date -Is)] [2/7] C SUNDIALS 6.4.1 benchmark (6 arms, 20 cases)"
taskset -c 0 "$TMP/rdi_c_sundials_bench" \
  --fixtures "$TMP/fixtures" --out "$RES/c_sundials.jsonl" --wall-cap 8.0

echo "[$(date -Is)] [3/7] C SUNDIALS LD_PRELOAD hot-loop allocation audit"
taskset -c 0 env LD_PRELOAD="$TMP/libmalloc_counter.so" "$TMP/rdi_c_sundials_bench" \
  --fixtures "$TMP/fixtures" --alloc-audit --out "$RES/c_alloc_audit.json" --wall-cap 8.0

echo "[$(date -Is)] [4/7] Fortran 4-lineage benchmark (7 arms, 20 cases)"
taskset -c 0 "$TMP/rdi_fortran_bench" \
  --fixtures "$TMP/fixtures" --out "$RES/fortran.jsonl" --wall-cap 8.0

echo "[$(date -Is)] [5/7] Fortran 4-lineage LD_PRELOAD hot-loop allocation audit"
taskset -c 0 env LD_PRELOAD="$TMP/libmalloc_counter.so" "$TMP/rdi_fortran_bench" \
  --fixtures "$TMP/fixtures" --alloc-audit --out "$RES/fortran_alloc_audit.json" --wall-cap 8.0

echo "[$(date -Is)] [6/7] Julia SciML OrdinaryDiffEq benchmark (7 arms, 20 cases)"
taskset -c 0 "$JULIA_BIN" --project="$TMP/julia_proj" \
  "$OUT/harnesses/rdi_julia_sciml_bench.jl" \
  --out "$RES/julia_sciml.jsonl" --wall-cap 8.0

echo "[$(date -Is)] [7/7] Python SciPy + JAX/Diffrax benchmark (6 arms, 20 cases)"
taskset -c 0 "$PY_BIN" -B "$OUT/harnesses/rdi_python_bench.py" \
  --out "$RES/python.jsonl" --wall-cap 8.0

POST_SNAP=$(snapshot_host "post_campaign")

python3 -B - "$OUT/HOST_CONTENTION.json" "$PRE_SNAP" "$POST_SNAP" <<'PY'
import json, pathlib, sys
out_path, pre_s, post_s = sys.argv[1], sys.argv[2], sys.argv[3]
doc = {
    "timing_authority": "diagnostic_only",
    "affinity": "taskset -c 0",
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
echo "[$(date -Is)] Campaign + aggregation COMPLETE"
