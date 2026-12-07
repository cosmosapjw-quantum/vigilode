#!/usr/bin/env python3
"""Cyclic-block rotated multi-ecosystem timing runner for VIGILODE-ADV-BENCH-R2-20261207 (B9 / D-07 / RL-N1).

Runs 2 warmup + 7 retained repeats per arm with cyclic block rotation across
Rust, C, Fortran, Julia, and Python on pinned core 2 (`taskset -c 2`, 1T),
recording `/proc/loadavg` and `/proc/stat` busy-% for core 2 and SMT sibling 14
on every block. `timing_authority` stays `diagnostic_only`.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import statistics
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from host_state import HostBlockWindow

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}


def run_arm_once(r2_root: Path, fixtures: Path, case_id: str, arm: str, rtol: float, warmups: int, repeats: int) -> dict[str, Any]:
    env = os.environ.copy()
    env.update(
        {
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "JULIA_NUM_THREADS": "1",
            "JULIA_PKG_OFFLINE": "true",
        }
    )
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf:
        out_p = Path(tf.name)
    try:
        if arm.startswith("vigilode_") or arm.startswith("diffsol_"):
            bin_p = r2_root / "rust_runner/target/measurement/rust_bench"
            cmd = [
                "taskset", "-c", "2", str(bin_p),
                "--fixtures", str(fixtures), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", str(warmups), "--repeats", str(repeats),
                "--out", str(out_p),
            ]
        elif arm.startswith(("cvode_", "arkode_", "ida_")):
            bin_p = r2_root / "c_runner/build/c_sundials_bench"
            cmd = [
                "taskset", "-c", "2", str(bin_p),
                "--fixtures", str(fixtures), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", str(warmups), "--repeats", str(repeats),
                "--out", str(out_p),
            ]
        elif arm.startswith(("dvode_", "radau5_", "rodas_", "fortran_")):
            py_p = r2_root / "fortran_runner/run_fortran.py"
            cmd = [
                "taskset", "-c", "2", sys.executable, str(py_p),
                "--fixtures", str(fixtures), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", str(warmups), "--repeats", str(repeats),
                "--out", str(out_p),
            ]
        elif arm.startswith("julia_"):
            py_p = r2_root / "julia_runner/run_julia.py"
            cmd = [
                "taskset", "-c", "2", sys.executable, str(py_p),
                "--fixtures", str(fixtures), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", str(warmups), "--repeats", str(repeats),
                "--out", str(out_p),
            ]
        else:
            py_venv = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/ext_env/py_venv/bin/python")
            py_exec = str(py_venv) if py_venv.is_file() else sys.executable
            py_p = r2_root / "python_runner/run_python.py"
            cmd = [
                "taskset", "-c", "2", py_exec, str(py_p),
                "--fixtures", str(fixtures), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", str(warmups), "--repeats", str(repeats),
                "--out", str(out_p),
            ]
        proc = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=180.0)
        if proc.returncode != 0:
            raise RuntimeError(f"arm {arm} failed ({proc.returncode}): {proc.stderr[:800]}")
        return json.loads(out_p.read_text())
    finally:
        if out_p.exists():
            out_p.unlink()


def run_rotated_cell(
    r2_root: Path,
    fixtures: Path,
    case_id: str,
    rtol: float,
    arms: list[str],
    passes: int = 2,
    warmups: int = 2,
    repeats: int = 7,
) -> dict[str, Any]:
    base_shift = int.from_bytes(hashlib.sha256(f"{case_id}:{rtol}".encode()).digest()[:4], "little")
    m = len(arms)
    pass_records = []
    for p_idx in range(passes):
        w = HostBlockWindow().start()
        order = [arms[(base_shift + p_idx + slot) % m] for slot in range(m)]
        arm_results = {}
        for arm in order:
            rec = run_arm_once(r2_root, fixtures, case_id, arm, rtol, warmups, repeats)
            samples = rec.get("timed_samples_seconds") or []
            arm_results[arm] = {
                "arm": arm,
                "language": rec.get("language"),
                "league": rec.get("league"),
                "terminal_state": rec.get("terminal_state"),
                "reached_t_end": rec.get("reached_t_end"),
                "warm_single_solve_seconds": rec.get("warm_single_solve_seconds"),
                "min_seconds": min(samples) if samples else None,
                "timed_samples_seconds": samples,
                "work": rec.get("work"),
                "states": rec.get("states"),
                "diagnostics": rec.get("diagnostics"),
            }
        host = w.stop()
        pass_records.append({"pass_index": p_idx, "rotation_order": order, "host_state": host, "arms": arm_results})

    summary = {}
    for arm in arms:
        mins = [pr["arms"][arm]["min_seconds"] for pr in pass_records if pr["arms"][arm]["min_seconds"] is not None]
        meds = [pr["arms"][arm]["warm_single_solve_seconds"] for pr in pass_records if pr["arms"][arm]["warm_single_solve_seconds"] is not None]
        summary[arm] = {
            "min_of_passes_seconds": min(mins) if mins else None,
            "pass_mins_seconds": mins,
            "pass_medians_seconds": meds,
            "pass_min_spread_pct": (100.0 * (max(mins) - min(mins)) / min(mins)) if len(mins) >= 2 and min(mins) > 0 else 0.0,
            "terminal_state": pass_records[-1]["arms"][arm]["terminal_state"],
            "work": pass_records[-1]["arms"][arm]["work"],
            "league": pass_records[-1]["arms"][arm]["league"],
        }
    return {
        "case_id": case_id,
        "rtol": rtol,
        "warmups": warmups,
        "repeats": repeats,
        "passes": passes,
        "summary": summary,
        "pass_records": pass_records,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--fixtures", type=Path, default=Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json"))
    ap.add_argument("--case", required=True)
    ap.add_argument("--rtol", type=float, default=1e-6)
    ap.add_argument("--arms", required=True, help="Comma-separated list of arms")
    ap.add_argument("--passes", type=int, default=2)
    ap.add_argument("--warmups", type=int, default=2)
    ap.add_argument("--repeats", type=int, default=7)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args()

    r2_root = Path(__file__).resolve().parents[1]
    res = run_rotated_cell(
        r2_root, args.fixtures, args.case, args.rtol,
        [a.strip() for a in args.arms.split(",") if a.strip()],
        passes=args.passes, warmups=args.warmups, repeats=args.repeats,
    )
    payload = {
        "schema": "vigilode.adv-bench-r2.rotated-block.v1",
        "unit": "VIGILODE-ADV-BENCH-R2-20261207",
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "governance": GOVERNANCE,
        "result": res,
    }
    text = json.dumps(payload, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text)
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
