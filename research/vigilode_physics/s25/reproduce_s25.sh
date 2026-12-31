#!/usr/bin/env bash
set -euo pipefail

# VigilODE S25 reproducer
# Default mode: stored-ledger verification (fast; does NOT re-integrate valid stored rows).
# --native mode: additionally builds physics_s25, runs Rust unit tests (physics_s25,
#   mol_v2_r2_contracts), and runs the unified `physics_s25 f1` self-test gate.

MODE="stored"
if [[ "${1:-}" == "--native" ]]; then
  MODE="native"
elif [[ -n "${1:-}" ]]; then
  echo "usage: bash research/vigilode_physics/s25/reproduce_s25.sh [--native]" >&2
  exit 2
fi

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/../../.." && pwd)"
S24_DIR="$ROOT/research/vigilode_physics/20261231_s24"
S25_DIR="$ROOT/research/vigilode_physics/s25"

echo "=== VigilODE S25 Reproduce ($MODE) ==="
echo "ROOT=$ROOT"

# 1. S24 integrity & stored replay
(cd "$S24_DIR" && sha256sum -c results/SHA256SUMS)
(cd "$ROOT" && bash research/vigilode_physics/20261231_s24/reproduce.sh)

# 2. S25 Python unit tests
python3 -m unittest discover -s "$S25_DIR" -p "test_*.py"

# 3. Validate all present step ledgers (finite JSON, allowed verdicts, CSV rows, commit hashes if git repo)
python3 - "$ROOT" <<'PY'
import csv, hashlib, json, math, subprocess, sys
from pathlib import Path

root = Path(sys.argv[1])
steps_dir = root / "research/vigilode_physics/s25/steps"
has_git = (root / ".git").exists()
allowed = {"PASS_SCOPED", "PARTIAL", "FAIL_REPRODUCED", "BLOCKED", "NOT_RUN"}

def check_finite(obj, loc="$"):
    if isinstance(obj, bool) or obj is None or isinstance(obj, (str, int)):
        return
    if isinstance(obj, float):
        if not math.isfinite(obj):
            raise ValueError(f"Non-finite float at {loc}: {obj}")
        return
    if isinstance(obj, (list, tuple)):
        for i, v in enumerate(obj):
            check_finite(v, f"{loc}[{i}]")
        return
    if isinstance(obj, dict):
        for k, v in obj.items():
            check_finite(v, f"{loc}.{k}")
        return
    raise TypeError(f"Unsupported type {type(obj)} at {loc}")

order = [
    "S0", "A1", "A2", "A3", "B1", "B2", "B3", "B4", "B5",
    "C1", "C2", "C3", "D1", "D2", "D3", "D4", "E1", "E2", "E3", "F1", "F2",
    "G1", "G2", "G3",
]
count = 0
for sid in order:
    rp = steps_dir / sid / "result.json"
    if not rp.exists():
        continue
    data = json.loads(rp.read_text(encoding="utf-8"))
    check_finite(data)
    assert data["step_id"] == sid, f"{sid}: mismatch"
    assert data["verdict"] in allowed, f"{sid}: invalid verdict {data['verdict']}"
    csvs = sorted((steps_dir / sid).glob("*.csv"))
    for cp in csvs:
        with cp.open(encoding="utf-8", newline="") as f:
            rows = list(csv.reader(f))
        assert len(rows) >= 2, f"{sid}: empty CSV {cp.name}"
    sha_note = "no-git"
    if has_git and data.get("source_sha256"):
        step_sha = subprocess.check_output(
            ["git", "log", "-1", "--format=%H", "--", f"research/vigilode_physics/s25/steps/{sid}/result.json"],
            cwd=root, text=True,
        ).strip()
        if step_sha:
            for rel, exp in data["source_sha256"].items():
                blob = subprocess.check_output(["git", "show", f"{step_sha}:{rel}"], cwd=root)
                act = hashlib.sha256(blob).hexdigest()
                assert act == exp, f"{sid} ({step_sha[:9]}): {rel} mismatch"
            sha_note = f"git@{step_sha[:9]}"
    print(f"{sid:3s} | {data['verdict']:15s} | csvs={len(csvs)} | {sha_note}")
    count += 1
print(f"VERIFIED_STEPS={count}")
PY

if [[ "$MODE" == "native" ]]; then
  export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-3}"
  export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 RAYON_NUM_THREADS=1
  export CARGO_INCREMENTAL=0
  (
    cd "$ROOT"
    if command -v git >/dev/null && git research admit 4000000000 >/dev/null 2>&1; then
      CARGO=(git research cargo)
    elif command -v git >/dev/null && git research status >/dev/null 2>&1; then
      export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-/media/cosmosapjw/backup/research-backups/cosmosapjw/current/build/vigilode-s25-agy-af567c63}"
      CARGO=(git research run 0 500000000 -- cargo +stable)
    else
      CARGO=(cargo)
    fi
    "${CARGO[@]}" build --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25
    "${CARGO[@]}" test --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25 -- --test-threads=1
    "${CARGO[@]}" test --offline --locked --profile measurement -p rodas5p-integrators --test mol_v2_r2_contracts -- --test-threads=1
    "${CARGO[@]}" run --offline --locked --profile measurement -p rodas5p-integrators --example physics_s25 -- f1
  )
fi
echo "REPRODUCE_S25_OK ($MODE)"
