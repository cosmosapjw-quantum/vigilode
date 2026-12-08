#!/usr/bin/env python3
"""AF-3 quiet-host block orchestrator for VIGILODE-REFEREE-EXEC-FIX-20261208.

Enforces the strict Revision-1 quiet precondition (research/referee_exec_20261207/RL-N1/PREREGISTRATION.md §3
and OWNER_QUESTIONS.md OQ-5 default):
  - 1-minute load < 0.5 at block start AND block end (from /proc/loadavg);
  - SMT siblings of pinned CPUs idle (< 5.0% busy over a 1.0 s /proc/stat sample)
    at block start AND block end:
      * 1T pinned to CPU 2 (`taskset -c 2`) -> SMT sibling CPU 14
      * 6T pinned to CPUs 0..5 (`taskset -c 0-5`) -> SMT siblings CPUs 12..17
  - Records /proc/loadavg and all 24 CPUs' busy % for every attempt and block.
  - NEVER stops, pauses, kills, or re-nices any other process.
  - Any block failing the start precondition is SKIPPED and recorded, NEVER run under load.

Blocks:
  - Block 1 (RL-N13): `rl_n13_eval_r2` on D1 & D7, 2 passes x cyclic rotation over
    [strict_1t (taskset -c 2), fast_1t (taskset -c 2), parallel_6t (taskset -c 0-5)],
    2 warmups + 7 repeats, state parity <= 1e-11, L-0331 >= 1.5x vs fast_1t.
  - Block 2 (RL-N15): `rl_n15_eval_r2` on D7, 2 passes x cyclic rotation over
    [peer_1t (taskset -c 2), peer_6t (taskset -c 0-5)] + WPD curve over rtol 1e-4..1e-8,
    explicit bit-identical FNV-1a state check between peer_1t and peer_6t.
  - Block 3 (RL-N1): 14 cells via `run_rotated_cell` (taskset -c 2) with per-cell
    pre/post quiet-host checks on CPU 2 / SMT sibling CPU 14 and Q8 quotability against
    frozen RAW_RUNS.jsonl.

Also supports `--verify-deterministic-parity` (1 warmup, 1 repeat, no timing claims)
to verify end-to-end deterministic state parity and runner wiring without touching
QUIET_PRECONDITION_ATTEMPTS.json.
"""
from __future__ import annotations

import argparse
import json
import math
import os
import statistics
import subprocess
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
KST = timezone(timedelta(hours=9))
PRESERVED = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

LOAD_1M_LIMIT = 0.5
CPU_IDLE_BUSY_LIMIT_PCT = 5.0
WPD_RTOLS = [1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7, 1e-7, 1e-8]

RL_N1_CELLS: list[tuple[str, float, list[str], str, str]] = [
    ("C1_imex6_noncommuting_band_n256", 1e-6, ["vigilode_rodas5p_banded", "vigilode_rodas5p_banded_unhoisted", "cvode_bdf_band", "rodas_band"], "vigilode_rodas5p_banded_unhoisted", "vigilode_rodas5p_banded"),
    ("C2_imex6_noncommuting_band_n1024", 1e-6, ["vigilode_rodas5p_banded", "vigilode_rodas5p_banded_unhoisted", "cvode_bdf_band", "rodas_band"], "vigilode_rodas5p_banded_unhoisted", "vigilode_rodas5p_banded"),
    ("C3_periodic_burgers_react_n256", 1e-6, ["vigilode_reg_sparse_dense", "vigilode_rodas5p_dense", "cvode_bdf_klu"], "vigilode_rodas5p_dense", "vigilode_reg_sparse_dense"),
    ("D7_adr_2d_mf_n4096", 1e-4, ["vigilode_reg_mf_column_tested_fast", "vigilode_rodas5p_mf", "cvode_bdf_spgmr", "julia_fbdf_gmres"], "vigilode_rodas5p_mf", "vigilode_reg_mf_column_tested_fast"),
    ("D7_adr_2d_mf_n4096", 1e-6, ["vigilode_reg_mf_column_tested_fast", "vigilode_rodas5p_mf", "cvode_bdf_spgmr", "julia_fbdf_gmres"], "vigilode_rodas5p_mf", "vigilode_reg_mf_column_tested_fast"),
    ("E1_robertson_dae", 1e-4, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E1_robertson_dae", 1e-6, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E1_robertson_dae", 1e-8, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E2_akzo_nobel_dae", 1e-4, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E2_akzo_nobel_dae", 1e-6, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E2_akzo_nobel_dae", 1e-8, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E3_transistor_amplifier_dae", 1e-4, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E3_transistor_amplifier_dae", 1e-6, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
    ("E3_transistor_amplifier_dae", 1e-8, ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"], "vigilode_rodas5p_mass", "vigilode_reg_mass_fast"),
]


def read_proc_stat() -> dict[int, tuple[int, int]]:
    out: dict[int, tuple[int, int]] = {}
    for line in Path("/proc/stat").read_text().splitlines():
        if line.startswith("cpu") and len(line) > 3 and line[3].isdigit():
            parts = line.split()
            cpu = int(parts[0][3:])
            vals = [int(x) for x in parts[1:]]
            idle = vals[3] + (vals[4] if len(vals) > 4 else 0)
            out[cpu] = (idle, sum(vals))
    return out


def sample_host_quiet(pinned_cpus: list[int], smt_siblings: list[int], window_s: float = 1.0) -> dict[str, Any]:
    s0 = read_proc_stat()
    load_start = Path("/proc/loadavg").read_text().strip()
    time.sleep(window_s)
    s1 = read_proc_stat()
    load_end = Path("/proc/loadavg").read_text().strip()
    load_1m = float(load_end.split()[0])
    busy_pct: dict[str, float] = {}
    for c in sorted(s0):
        di = s1[c][0] - s0[c][0]
        dt = s1[c][1] - s0[c][1]
        busy_pct[str(c)] = round(100.0 * (1.0 - di / max(dt, 1)), 2)

    sibling_max = max(busy_pct[str(c)] for c in smt_siblings)
    pinned_max = max(busy_pct[str(c)] for c in pinned_cpus)
    reasons = []
    if load_1m >= LOAD_1M_LIMIT:
        reasons.append(f"load_1m={load_1m:.2f} >= {LOAD_1M_LIMIT}")
    if sibling_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"max_smt_sibling_busy_pct={sibling_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if pinned_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"max_pinned_cpu_busy_pct={pinned_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")

    now = datetime.now(KST)
    return {
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "loadavg_window_start": load_start,
        "loadavg": load_end,
        "load_1m": load_1m,
        "pinned_cpus": pinned_cpus,
        "smt_siblings": smt_siblings,
        "max_pinned_cpu_busy_pct": pinned_max,
        "max_smt_sibling_busy_pct": sibling_max,
        "cpu_busy_pct": busy_pct,
        "quiet_ok": len(reasons) == 0,
        "fail_reasons": reasons,
    }


def rel_l2_vec(a: list[float], b: list[float]) -> float:
    if len(a) != len(b):
        return float("inf")
    d2 = sum((x - y) * (x - y) for x, y in zip(a, b))
    b2 = sum(y * y for y in b)
    return math.sqrt(d2) / max(math.sqrt(b2), 1.0)


def max_rel_err_states(states: list[list[float]], ref_states: list[list[float]]) -> float | None:
    if not states or not ref_states:
        return None
    if len(states) == len(ref_states):
        s_a, s_b = states, ref_states
    else:
        s_a, s_b = [states[-1]], [ref_states[-1]]
    denom = max(1.0, max(abs(x) for r in s_b for x in r))
    num = max(abs(a - b) for r1, r2 in zip(s_a, s_b) for a, b in zip(r1, r2))
    return num / denom


def interpolate_log_wall_vs_log_err(
    curve_a: list[tuple[float, float]], curve_b: list[tuple[float, float]]
) -> list[dict[str, Any]]:
    """Interpolate log(wall) against log(err) ONLY at errors reached by both methods."""
    a_sorted = sorted(curve_a, key=lambda p: p[0])
    b_sorted = sorted(curve_b, key=lambda p: p[0])
    lo = max(a_sorted[0][0], b_sorted[0][0])
    hi = min(a_sorted[-1][0], b_sorted[-1][0])
    if lo >= hi:
        return []

    def interp(pts: list[tuple[float, float]], err: float) -> float:
        le = math.log10(err)
        for i in range(len(pts) - 1):
            e0, w0 = pts[i]
            e1, w1 = pts[i + 1]
            if e0 <= err <= e1:
                le0, le1 = math.log10(e0), math.log10(e1)
                lw0, lw1 = math.log10(w0), math.log10(w1)
                t = (le - le0) / max(le1 - le0, 1e-30)
                return 10.0 ** (lw0 + t * (lw1 - lw0))
        raise ValueError("err outside range")

    targets = [10.0 ** (math.log10(lo) + i * (math.log10(hi) - math.log10(lo)) / 4.0) for i in range(5)]
    rows = []
    for err in targets:
        wa = interp(a_sorted, err)
        wb = interp(b_sorted, err)
        rows.append({
            "matched_rel_l2_err": err,
            "peer_6t_wall_s": wa,
            "rodas5p_1t_wall_s": wb,
            "rodas5p_over_peer_6t_speedup": wb / wa,
        })
    return rows


def run_rl_n13_single(
    rl_n13_r2_bin: Path,
    case: str,
    arm: str,
    warmups: int,
    repeats: int,
    emit_state: bool = False,
) -> dict[str, Any]:
    cpus = "0-5" if arm == "parallel_6t" else "2"
    env = os.environ.copy()
    env.update({
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "RAYON_NUM_THREADS": "6" if arm == "parallel_6t" else "1",
    })
    cmd = [
        "taskset", "-c", cpus, str(rl_n13_r2_bin),
        "--case", case,
        "--arm", arm,
        "--warmups", str(warmups),
        "--repeats", str(repeats),
    ]
    if emit_state:
        cmd.append("--emit-state")
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=True)
    return json.loads(proc.stdout)


def run_rl_n15_single(
    rl_n15_r2_bin: Path,
    arm: str,
    rtol: float,
    warmups: int,
    repeats: int,
) -> dict[str, Any]:
    cpus = "2" if arm.endswith("_1t") else "0-5"
    env = os.environ.copy()
    env.update({
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "RAYON_NUM_THREADS": "1" if arm.endswith("_1t") else "6",
    })
    cmd = [
        "taskset", "-c", cpus, str(rl_n15_r2_bin),
        "--arm", arm,
        "--rtol", f"{rtol:.1e}",
        "--warmups", str(warmups),
        "--repeats", str(repeats),
    ]
    proc = subprocess.run(cmd, env=env, capture_output=True, text=True, check=True)
    return json.loads(proc.stdout)


def load_frozen_ranges() -> dict[tuple[str, str, float], dict[str, Any]]:
    frozen_ranges: dict[tuple[str, str, float], dict[str, Any]] = {}
    raw_path = PRESERVED / "raw_runs/RAW_RUNS.jsonl"
    for line in raw_path.read_text().splitlines():
        if not line.strip():
            continue
        r = json.loads(line)
        if r.get("timing_mode") != "warm":
            continue
        samples = r.get("timed_samples_seconds") or []
        if not samples:
            continue
        k = (r["case_id"], r["arm"], float(r["rtol"]))
        if k not in frozen_ranges:
            frozen_ranges[k] = {
                "min": min(samples),
                "max": max(samples),
                "median": r.get("warm_single_solve_seconds"),
            }
    return frozen_ranges


def run_deterministic_parity_selfcheck() -> int:
    """Run 1-warmup / 1-repeat deterministic parity & wiring self-check (no timing claims)."""
    runner_dir = ROOT / "benchmarks/adversarial_r2/rust_runner/target/measurement"
    rl_n13_r2_bin = runner_dir / "rl_n13_eval_r2"
    rl_n15_r2_bin = runner_dir / "rl_n15_eval_r2"

    # 1. RL-N13 deterministic parity on D1 & D7
    n13_cases: dict[str, Any] = {}
    n13_ok = True
    for case in ("d1", "d7"):
        res_strict = run_rl_n13_single(rl_n13_r2_bin, case, "strict_1t", warmups=1, repeats=1, emit_state=False)
        res_fast = run_rl_n13_single(rl_n13_r2_bin, case, "fast_1t", warmups=1, repeats=1, emit_state=True)
        res_par = run_rl_n13_single(rl_n13_r2_bin, case, "parallel_6t", warmups=1, repeats=1, emit_state=True)
        parity = rel_l2_vec(res_fast.pop("final_state"), res_par.pop("final_state"))
        op_ok = (
            res_strict["operator_parity_rel_l2"] <= 1e-14
            and res_fast["operator_parity_rel_l2"] <= 1e-14
            and res_par["operator_parity_rel_l2"] <= 1e-14
        )
        case_ok = op_ok and (parity <= 1e-11)
        n13_ok = n13_ok and case_ok
        n13_cases[case] = {
            "case_id": res_fast["case_id"],
            "n": res_fast["n"],
            "operator_parity_rel_l2": res_fast["operator_parity_rel_l2"],
            "state_parity_6t_vs_fast_1t": parity,
            "parity_ok_le_1e11": parity <= 1e-11,
            "strict_1t_fnv1a": res_strict["final_state_fnv1a"],
            "fast_1t_fnv1a": res_fast["final_state_fnv1a"],
            "parallel_6t_fnv1a": res_par["final_state_fnv1a"],
            "strict_1t_jvps": res_strict["jvp_calls"],
            "fast_1t_jvps": res_fast["jvp_calls"],
            "parallel_6t_jvps": res_par["jvp_calls"],
            "fast_1t_linear_iters": res_fast["linear_iterations"],
            "parallel_6t_linear_iters": res_par["linear_iterations"],
            "rel_l2_err_fast_1t_vs_ref": res_fast["rel_l2_err_vs_ref"],
            "rel_l2_err_parallel_6t_vs_ref": res_par["rel_l2_err_vs_ref"],
            "ok": case_ok,
        }

    # 2. RL-N15 deterministic parity (Peer 1T == Peer 6T bit-identical + RODAS5P 1T smoke)
    p1 = run_rl_n15_single(rl_n15_r2_bin, "peer_1t", 1e-6, warmups=1, repeats=1)
    p6 = run_rl_n15_single(rl_n15_r2_bin, "peer_6t", 1e-6, warmups=1, repeats=1)
    r1 = run_rl_n15_single(rl_n15_r2_bin, "rodas5p_1t", 1e-6, warmups=1, repeats=1)
    n15_fnv_match = p1["final_state_fnv1a"] == p6["final_state_fnv1a"]
    n15_ok = (
        n15_fnv_match
        and math.isfinite(p1["rel_l2_err"])
        and math.isfinite(r1["rel_l2_err"])
        and p1["rel_l2_err"] == p6["rel_l2_err"]
    )
    n15_block = {
        "rtol": 1e-6,
        "peer_1t_fnv1a": p1["final_state_fnv1a"],
        "peer_6t_fnv1a": p6["final_state_fnv1a"],
        "peer_1t_vs_6t_bit_identical": n15_fnv_match,
        "peer_1t_rel_l2_err": p1["rel_l2_err"],
        "peer_6t_rel_l2_err": p6["rel_l2_err"],
        "rodas5p_1t_rel_l2_err": r1["rel_l2_err"],
        "peer_1t_jvps": p1.get("jvp_calls"),
        "peer_6t_jvps": p6.get("jvp_calls"),
        "rodas5p_1t_jvps": r1.get("jvp_calls"),
        "ok": n15_ok,
    }

    # 3. RL-N1 1-cell wiring smoke via run_rotated_cell (E1_robertson_dae @ 1e-6)
    sys.path.insert(0, str(ROOT / "benchmarks/adversarial_r2/orchestrator"))
    from run_block_rotated import run_rotated_cell  # noqa: E402

    fixtures = PRESERVED / "spec_fixtures.json"
    refs_doc = json.loads((PRESERVED / "references/REFERENCES.json").read_text())
    refs_by_case = refs_doc.get("cases", refs_doc)
    r2_root = ROOT / "benchmarks/adversarial_r2"
    smoke_arms = ["vigilode_reg_mass_fast", "vigilode_rodas5p_mass", "radau5_mass", "rodas_mass"]
    cell = run_rotated_cell(r2_root, fixtures, "E1_robertson_dae", 1e-6, smoke_arms, passes=1, warmups=1, repeats=1)
    ref_states = refs_by_case["E1_robertson_dae"].get("states") or refs_by_case["E1_robertson_dae"].get("ref_states")
    arm_smoke = {}
    n1_smoke_ok = True
    for arm in smoke_arms:
        ad = cell["pass_records"][0]["arms"][arm]
        err = max_rel_err_states(ad.get("states") or [], ref_states)
        ok_arm = (ad["terminal_state"] == "COMPLETE_OK") and (err is not None) and (err <= 1e-3)
        n1_smoke_ok = n1_smoke_ok and ok_arm
        arm_smoke[arm] = {
            "terminal_state": ad["terminal_state"],
            "max_rel_err": err,
            "work": ad["work"],
            "ok": ok_arm,
        }

    all_ok = bool(n13_ok and n15_ok and n1_smoke_ok)
    now = datetime.now(KST)
    doc = {
        "schema": "vigilode.referee-exec-fix-20261208.af3-deterministic-parity-selfcheck.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-3",
        "scope": "DETERMINISTIC_STATE_AND_HARNESS_SELFCHECK_ONLY_NO_TIMING_CLAIMS",
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "host_loadavg": Path("/proc/loadavg").read_text().strip(),
        "governance": GOVERNANCE,
        "rl_n13_single_arm_r2": {"ok": n13_ok, "cases": n13_cases},
        "rl_n15_single_arm_r2": n15_block,
        "rl_n1_rotated_cell_smoke": {
            "case_id": "E1_robertson_dae",
            "rtol": 1e-6,
            "total_configured_cells": len(RL_N1_CELLS),
            "arms": arm_smoke,
            "ok": n1_smoke_ok,
        },
        "all_deterministic_checks_pass": all_ok,
    }
    out_path = HERE / "DETERMINISTIC_PARITY_SELFCHECK.json"
    out_path.write_text(json.dumps(doc, indent=2) + "\n")
    print(json.dumps({
        "all_deterministic_checks_pass": all_ok,
        "rl_n13_d1_parity": n13_cases["d1"]["state_parity_6t_vs_fast_1t"],
        "rl_n13_d7_parity": n13_cases["d7"]["state_parity_6t_vs_fast_1t"],
        "rl_n15_peer_1t_vs_6t_bit_identical": n15_fnv_match,
        "rl_n1_smoke_ok": n1_smoke_ok,
    }, indent=2))
    return 0 if all_ok else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="AF-3 strict quiet-host re-measurement orchestrator")
    parser.add_argument("--max-attempts", type=int, default=3, help="Precondition check attempts before leaving AF-3 open")
    parser.add_argument("--wait-seconds", type=float, default=10.0, help="Seconds between quiet-check attempts")
    parser.add_argument(
        "--append-existing",
        action="store_true",
        help="Preserve prior attempts from QUIET_PRECONDITION_ATTEMPTS.json and number new attempts sequentially",
    )
    parser.add_argument(
        "--verify-deterministic-parity",
        action="store_true",
        help="Run load-independent 1-warmup/1-repeat state parity & wiring self-check (no timing claims; does not modify QUIET_PRECONDITION_ATTEMPTS.json)",
    )
    args = parser.parse_args()

    if args.verify_deterministic_parity:
        return run_deterministic_parity_selfcheck()

    out_file = HERE / "QUIET_PRECONDITION_ATTEMPTS.json"
    attempts: list[dict[str, Any]] = []
    if args.append_existing and out_file.is_file():
        prior = json.loads(out_file.read_text())
        attempts.extend(prior.get("attempts", []))
    start_idx = len(attempts) + 1
    quiet_6t_ok = False
    quiet_1t_ok = False

    for offset in range(args.max_attempts):
        idx = start_idx + offset
        snap_6t = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        snap_1t = {
            **snap_6t,
            "pinned_cpus": [2],
            "smt_siblings": [14],
            "max_pinned_cpu_busy_pct": snap_6t["cpu_busy_pct"]["2"],
            "max_smt_sibling_busy_pct": snap_6t["cpu_busy_pct"]["14"],
        }
        r1 = []
        if snap_1t["load_1m"] >= LOAD_1M_LIMIT:
            r1.append(f"load_1m={snap_1t['load_1m']:.2f} >= {LOAD_1M_LIMIT}")
        if snap_1t["max_smt_sibling_busy_pct"] >= CPU_IDLE_BUSY_LIMIT_PCT:
            r1.append(f"cpu14_busy_pct={snap_1t['max_smt_sibling_busy_pct']:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
        if snap_1t["max_pinned_cpu_busy_pct"] >= CPU_IDLE_BUSY_LIMIT_PCT:
            r1.append(f"cpu2_busy_pct={snap_1t['max_pinned_cpu_busy_pct']:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
        snap_1t["quiet_ok"] = len(r1) == 0
        snap_1t["fail_reasons"] = r1

        attempts.append({
            "attempt": idx,
            "block_scope_6t_and_mixed": {
                "timestamp_kst": snap_6t["timestamp_kst"],
                "loadavg": snap_6t["loadavg"],
                "load_1m": snap_6t["load_1m"],
                "pinned_cpus": snap_6t["pinned_cpus"],
                "smt_siblings": snap_6t["smt_siblings"],
                "max_pinned_cpu_busy_pct": snap_6t["max_pinned_cpu_busy_pct"],
                "max_smt_sibling_busy_pct": snap_6t["max_smt_sibling_busy_pct"],
                "quiet_ok": snap_6t["quiet_ok"],
                "fail_reasons": snap_6t["fail_reasons"],
            },
            "block_scope_1t": {
                "timestamp_kst": snap_1t["timestamp_kst"],
                "loadavg": snap_1t["loadavg"],
                "load_1m": snap_1t["load_1m"],
                "pinned_cpus": snap_1t["pinned_cpus"],
                "smt_siblings": snap_1t["smt_siblings"],
                "max_pinned_cpu_busy_pct": snap_1t["max_pinned_cpu_busy_pct"],
                "max_smt_sibling_busy_pct": snap_1t["max_smt_sibling_busy_pct"],
                "quiet_ok": snap_1t["quiet_ok"],
                "fail_reasons": snap_1t["fail_reasons"],
            },
            "all_24_cpu_busy_pct": snap_6t["cpu_busy_pct"],
        })
        if snap_6t["quiet_ok"]:
            quiet_6t_ok = True
        if snap_1t["quiet_ok"]:
            quiet_1t_ok = True
        if quiet_6t_ok and quiet_1t_ok:
            break
        if offset + 1 < args.max_attempts:
            time.sleep(args.wait_seconds)

    blocks_executed: dict[str, Any] = {}
    blocks_skipped: list[dict[str, Any]] = []

    runner_dir = ROOT / "benchmarks/adversarial_r2/rust_runner/target/measurement"
    rl_n13_r2_bin = runner_dir / "rl_n13_eval_r2"
    rl_n15_r2_bin = runner_dir / "rl_n15_eval_r2"

    # Block 1: RL-N13 (2 passes x cyclic rotation, 2 warmups + 7 repeats, pinned 1T=CPU2 / 6T=CPU0-5)
    pre_13 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    if pre_13["quiet_ok"]:
        n13_arms = ["strict_1t", "fast_1t", "parallel_6t"]
        case_summaries: dict[str, Any] = {}
        all_parity_ok = True
        all_l0331_ok = True
        for case in ("d1", "d7"):
            passes_c = []
            state_fast: list[float] | None = None
            state_par: list[float] | None = None
            for p_idx in range(2):
                order = [n13_arms[(p_idx + slot) % len(n13_arms)] for slot in range(len(n13_arms))]
                p_res: dict[str, Any] = {}
                for arm in order:
                    emit = (p_idx == 0) and (arm in ("fast_1t", "parallel_6t"))
                    rec = run_rl_n13_single(rl_n13_r2_bin, case, arm, warmups=2, repeats=7, emit_state=emit)
                    if emit:
                        st = rec.pop("final_state")
                        if arm == "fast_1t":
                            state_fast = st
                        else:
                            state_par = st
                    p_res[arm] = rec
                passes_c.append({"pass_index": p_idx, "rotation_order": order, "arms": p_res})
            parity = rel_l2_vec(state_fast or [], state_par or [])
            min_strict = min(p["arms"]["strict_1t"]["min_seconds"] for p in passes_c)
            min_fast = min(p["arms"]["fast_1t"]["min_seconds"] for p in passes_c)
            min_par = min(p["arms"]["parallel_6t"]["min_seconds"] for p in passes_c)
            speedup_vs_fast = min_fast / min_par
            speedup_vs_strict = min_strict / min_par
            p_ok = parity <= 1e-11
            l_ok = speedup_vs_fast >= 1.5
            all_parity_ok = all_parity_ok and p_ok
            all_l0331_ok = all_l0331_ok and l_ok
            case_summaries[case] = {
                "case_id": passes_c[0]["arms"]["fast_1t"]["case_id"],
                "n": passes_c[0]["arms"]["fast_1t"]["n"],
                "min_strict_1t_ms": min_strict * 1e3,
                "min_fast_1t_ms": min_fast * 1e3,
                "min_parallel_6t_ms": min_par * 1e3,
                "speedup_6t_over_fast_1t": speedup_vs_fast,
                "speedup_6t_over_strict_1t": speedup_vs_strict,
                "state_parity_6t_vs_fast_1t": parity,
                "parity_ok_le_1e11": p_ok,
                "meets_l0331_1_5x_vs_fast_1t": l_ok,
                "passes": passes_c,
            }
        post_13 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        blocks_executed["RL-N13"] = {
            "status": "QUIET_PASS" if post_13["quiet_ok"] else "INVALIDATED_END_PRECONDITION_FAILED",
            "pre_host": pre_13,
            "post_host": post_13,
            "all_parity_ok_le_1e11": all_parity_ok,
            "all_meets_l0331_1_5x_vs_fast_1t": all_l0331_ok,
            "cases": case_summaries,
        }
    else:
        blocks_skipped.append({"block": "RL-N13", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_13})

    # Block 2: RL-N15 (Peer 1T vs Peer 6T, 2 passes x cyclic rotation + WPD curve over rtol 1e-4..1e-8)
    pre_15 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    if pre_15["quiet_ok"]:
        passes = []
        for p_idx in range(2):
            order = ["peer_1t", "peer_6t"] if p_idx % 2 == 0 else ["peer_6t", "peer_1t"]
            p_res = {}
            for arm in order:
                p_res[arm] = run_rl_n15_single(rl_n15_r2_bin, arm, 1e-6, warmups=2, repeats=7)
            passes.append(p_res)
        wpd_peer = []
        wpd_rod = []
        for rtol in WPD_RTOLS:
            for arm, dest in [("peer_6t", wpd_peer), ("rodas5p_1t", wpd_rod)]:
                dest.append(run_rl_n15_single(rl_n15_r2_bin, arm, rtol, warmups=2, repeats=7))
        post_15 = sample_host_quiet([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
        p1_med = statistics.median([x["peer_1t"]["median_seconds"] for x in passes])
        p6_med = statistics.median([x["peer_6t"]["median_seconds"] for x in passes])
        fnv_match = all(x["peer_1t"]["final_state_fnv1a"] == x["peer_6t"]["final_state_fnv1a"] for x in passes)
        matched = interpolate_log_wall_vs_log_err(
            [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_peer],
            [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_rod],
        )
        blocks_executed["RL-N15"] = {
            "status": "QUIET_PASS" if (post_15["quiet_ok"] and fnv_match) else "INVALIDATED_END_PRECONDITION_FAILED",
            "pre_host": pre_15,
            "post_host": post_15,
            "peer_1t_vs_6t_fnv1a_match": fnv_match,
            "peer_1t_vs_6t_passes": passes,
            "peer_6t_over_1t_speedup": p1_med / p6_med,
            "wpd_peer_6t": wpd_peer,
            "wpd_rodas5p_1t": wpd_rod,
            "matched_error_comparison": matched,
        }
    else:
        blocks_skipped.append({"block": "RL-N15", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_15})

    # Block 3: RL-N1 (14 cells, 1T on CPU 2 / SMT sibling CPU 14 via run_rotated_cell)
    pre_n1 = sample_host_quiet([2], [14], window_s=1.0)
    if pre_n1["quiet_ok"]:
        sys.path.insert(0, str(ROOT / "benchmarks/adversarial_r2/orchestrator"))
        from run_block_rotated import run_rotated_cell  # noqa: E402

        fixtures = PRESERVED / "spec_fixtures.json"
        refs_doc = json.loads((PRESERVED / "references/REFERENCES.json").read_text())
        refs_by_case = refs_doc.get("cases", refs_doc)
        frozen_ranges = load_frozen_ranges()
        r2_root = ROOT / "benchmarks/adversarial_r2"

        rows = []
        q8_quotable_count = 0
        r1_quiet_count = 0
        aborted_mid_block = False
        for cid, rtol, arms, anchor_arm, cand_arm in RL_N1_CELLS:
            c_pre = sample_host_quiet([2], [14], window_s=1.0)
            if not c_pre["quiet_ok"]:
                aborted_mid_block = True
                rows.append({"case_id": cid, "rtol": rtol, "status": "ABORTED_PRE_CHECK_BUSY", "pre_host": c_pre})
                break
            frozen_lookup_arm = "vigilode_rodas5p_banded" if anchor_arm == "vigilode_rodas5p_banded_unhoisted" else anchor_arm
            cell = run_rotated_cell(r2_root, fixtures, cid, rtol, arms, passes=2, warmups=2, repeats=7)
            c_post = sample_host_quiet([2], [14], window_s=1.0)
            ref_entry = refs_by_case.get(cid, {})
            ref_states = ref_entry.get("states") or ref_entry.get("ref_states") or []

            arm_errors = {}
            for pr in cell["pass_records"]:
                for a, ad in pr["arms"].items():
                    if a not in arm_errors:
                        arm_errors[a] = max_rel_err_states(ad.get("states") or [], ref_states)
                    ad.pop("states", None)

            anchor_min = cell["summary"][anchor_arm]["min_of_passes_seconds"]
            cand_min = cell["summary"][cand_arm]["min_of_passes_seconds"]
            speedup = (anchor_min / cand_min) if (anchor_min and cand_min and cand_min > 0) else None

            fr = frozen_ranges.get((cid, frozen_lookup_arm, rtol))
            anchor_meds = cell["summary"][anchor_arm]["pass_medians_seconds"]
            anchor_med_best = min(anchor_meds) if anchor_meds else None
            in_frozen_range = (
                fr is not None
                and anchor_med_best is not None
                and (fr["min"] <= anchor_med_best <= fr["max"])
            )
            within_5pct = (
                fr is not None
                and fr["median"]
                and anchor_med_best is not None
                and abs(anchor_med_best - fr["median"]) / fr["median"] <= 0.05
            )
            quiet_both_passes = (
                c_pre["quiet_ok"]
                and c_post["quiet_ok"]
                and all(pr["host_state"]["quiet_load_lt_0_5_and_sibling_idle"] for pr in cell["pass_records"])
            )
            if in_frozen_range:
                q8_quotable_count += 1
            if quiet_both_passes and within_5pct:
                r1_quiet_count += 1

            rows.append({
                "case_id": cid,
                "rtol": rtol,
                "status": "QUIET_PASS" if quiet_both_passes else "INVALIDATED_BUSY_DURING_CELL",
                "anchor_arm": anchor_arm,
                "candidate_arm": cand_arm,
                "same_process_min_speedup_anchor_over_cand": speedup,
                "arm_rel_errors": arm_errors,
                "frozen_anchor_range": fr,
                "anchor_best_pass_median": anchor_med_best,
                "quotable_q8_inside_frozen_7rep_range": bool(in_frozen_range),
                "quotable_r1_load_lt_0_5_and_within_5pct": bool(quiet_both_passes and within_5pct),
                "summary": cell["summary"],
                "pre_host": c_pre,
                "post_host": c_post,
                "pass_host_states": [pr["host_state"] for pr in cell["pass_records"]],
            })

        post_n1 = sample_host_quiet([2], [14], window_s=1.0)
        out_n1 = HERE / "RL_N1_QUIET_RERUN.json"
        out_n1_doc = {
            "schema": "vigilode.referee-exec-fix-20261208.rl-n1-quiet-rerun.v1",
            "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
            "item": "AF-3",
            "timestamp_utc": datetime.now(timezone.utc).isoformat(),
            "governance": GOVERNANCE,
            "cells_configured": len(RL_N1_CELLS),
            "cells_recorded": len(rows),
            "aborted_mid_block": aborted_mid_block,
            "q8_quotable_cells": q8_quotable_count,
            "r1_quiet_and_within_5pct_cells": r1_quiet_count,
            "cells": rows,
        }
        out_n1.write_text(json.dumps(out_n1_doc, indent=2) + "\n")
        all_cells_quiet = (
            not aborted_mid_block
            and len(rows) == len(RL_N1_CELLS)
            and all(r.get("status") == "QUIET_PASS" for r in rows)
            and post_n1["quiet_ok"]
        )
        blocks_executed["RL-N1"] = {
            "status": "QUIET_PASS" if all_cells_quiet else "PARTIAL_OR_INVALIDATED_BUSY",
            "pre_host": pre_n1,
            "post_host": post_n1,
            "cells_recorded": len(rows),
            "q8_quotable_cells": q8_quotable_count,
            "r1_quiet_and_within_5pct_cells": r1_quiet_count,
            "output_file": str(out_n1.relative_to(ROOT)),
        }
    else:
        blocks_skipped.append({"block": "RL-N1 (14 cells)", "status": "SKIPPED_PRECONDITION_FAILED", "host": pre_n1})

    receipt = {
        "schema": "vigilode.referee-exec-fix-20261208.af3-quiet-attempts.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "item": "AF-3",
        "governance": GOVERNANCE,
        "precondition": {
            "source": "research/referee_exec_20261207/RL-N1/PREREGISTRATION.md section 3; OWNER_QUESTIONS.md OQ-5 default",
            "load_1m_lt": LOAD_1M_LIMIT,
            "smt_sibling_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "pinned_cpu_busy_lt_pct": CPU_IDLE_BUSY_LIMIT_PCT,
            "processes_stopped_or_reniced": 0,
        },
        "attempts": attempts,
        "blocks_executed_count": len(blocks_executed),
        "blocks_skipped_count": len(blocks_skipped),
        "blocks_executed": blocks_executed,
        "blocks_skipped": blocks_skipped,
        "overall_status": "OPEN_AWAITING_QUIET_HOST" if blocks_skipped else "COMPLETED_QUIET_DIAGNOSTIC",
    }
    out_file.write_text(json.dumps(receipt, indent=2) + "\n")
    print(json.dumps({
        "overall_status": receipt["overall_status"],
        "attempts": len(attempts),
        "blocks_executed": len(blocks_executed),
        "blocks_skipped": len(blocks_skipped),
        "last_load_1m": attempts[-1]["block_scope_6t_and_mixed"]["load_1m"],
        "last_max_smt_busy_6t": attempts[-1]["block_scope_6t_and_mixed"]["max_smt_sibling_busy_pct"],
        "last_cpu14_busy_1t": attempts[-1]["block_scope_1t"]["max_smt_sibling_busy_pct"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
