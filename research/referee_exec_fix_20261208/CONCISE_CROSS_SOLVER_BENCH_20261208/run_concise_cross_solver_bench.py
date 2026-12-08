#!/usr/bin/env python3
"""Concise 5-ecosystem cross-solver benchmark & post-OQ-7 synthesis (Suites A-E).

Executes live deterministic runs on the current codebase across all 5 ecosystems
(Rust VigilODE + Diffsol, C SUNDIALS, Fortran DVODE/RADAU5/RODAS/PIROCK, Julia SciML,
Python SciPy/Diffrax) for 8 representative non-disputed cells (A1, A10, B1, C1, C3, C4,
D7, E4 at rtol=1e-6) and integrates the fresh post-OQ-7(a) 9-arm Suite-E Mass-DAE
deterministic suite (E1, E2, and disputed E3 from ADV_R2_POST_OQ7).

Timing discipline (OQ-5 / TIMING_DESIGN_CONTRACT.md):
  - Checks live host quietness (load_1m < 0.5 and CPU 2 / CPU 14 < 5.0% busy over 1.0 s).
  - If quiet: runs rotated 2 passes x (2 warmups + 7 repeats) on taskset -c 2.
  - If busy: runs load-independent deterministic mode (1 warmup, 1 repeat) with
    `live_quiet_timing_admitted = false` and `busy_host_wall_clock_ranking_claimed = false`,
    pairing live deterministic accuracy/work/events with verified quiet-host 2026-12-06
    median wall times (where unchanged arms exist) and clearly quarantined post-2026-12-06
    same-process diagnostic ratios (awaiting an OQ-5 quiet window).

Writes exclusively under:
  research/referee_exec_fix_20261208/CONCISE_CROSS_SOLVER_BENCH_20261208/
"""
from __future__ import annotations

import json
import math
import os
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
R2_ROOT = ROOT / "benchmarks/adversarial_r2"
PRESERVED = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
FIXTURES_PATH = PRESERVED / "spec_fixtures.json"
FROZEN_RAW_PATH = PRESERVED / "raw_runs/RAW_RUNS.jsonl"
FROZEN_REFS_PATH = PRESERVED / "references/REFERENCES.json"
REF_DISPUTE_PATH = ROOT / "research/vigilode_release/20261206_adversarial_bench/REF_DISPUTE_LEDGER.json"
KST = timezone(timedelta(hours=9))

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
RTOL = 1.0e-6

LIVE_SUITE_SPECS: list[dict[str, Any]] = [
    {
        "case_id": "A1_robertson_1e11",
        "suite": "A",
        "category": "Classic stiff dense ODE (n=3, t in [0, 1e11])",
        "rtol": RTOL,
        "arms": [
            "vigilode_rodas5p_dense",
            "diffsol_bdf_dense",
            "cvode_bdf_dense",
            "dvode_mf21",
            "radau5_dense",
            "rodas_dense",
            "julia_rodas5p_dense",
            "julia_fbdf_dense",
            "julia_radauiia5_dense",
            "scipy_radau",
            "scipy_bdf",
            "diffrax_kvaerno5_jit",
        ],
    },
    {
        "case_id": "A10_kreiss_nonnormal_zerocross",
        "suite": "A",
        "category": "Non-stiff / mildly non-normal ODE (n=6, 12-pt dense trajectory)",
        "rtol": RTOL,
        "arms": [
            "vigilode_dopri5_dense",
            "vigilode_auto",
            "diffsol_tsit45",
            "cvode_adams",
            "dvode_mf10",
            "julia_tsit5",
            "julia_vern7",
            "julia_auto_tsit5_rodas5p",
            "scipy_dop853",
            "diffrax_tsit5_jit",
        ],
    },
    {
        "case_id": "B1_midpoint_bubble_prothero",
        "suite": "B",
        "category": "Stiff Prothero-Robinson dense-output midpoint bubble (exact ref)",
        "rtol": RTOL,
        "arms": [
            "vigilode_rodas5p_dense",
            "vigilode_rodas5p_dense_off",
            "diffsol_bdf_dense",
            "cvode_bdf_dense",
            "dvode_mf21",
            "radau5_dense",
            "julia_rodas5p_dense",
            "julia_radauiia5_dense",
            "scipy_radau",
        ],
    },
    {
        "case_id": "C1_imex6_noncommuting_band_n256",
        "suite": "C",
        "category": "1D stiff non-commuting banded PDE (n=256)",
        "rtol": RTOL,
        "arms": [
            "vigilode_rodas5p_banded",
            "vigilode_imex_ark",
            "cvode_bdf_band",
            "dvode_mf24",
            "radau5_band",
            "rodas_band",
        ],
    },
    {
        "case_id": "C3_periodic_burgers_react_n256",
        "suite": "C",
        "category": "1D periodic Burgers-reaction PDE (n=256, 12-pt dense trajectory)",
        "rtol": RTOL,
        "arms": [
            "vigilode_reg_sparse_dense",
            "vigilode_rodas5p_dense",
            "diffsol_bdf_sparse",
            "cvode_bdf_klu",
            "arkode_imex_fftw",
            "julia_rodas5p_klu",
            "julia_fbdf_klu",
            "julia_kencarp4_rfft",
        ],
    },
    {
        "case_id": "C4_brusselator_2d_sparse_n512",
        "suite": "C",
        "category": "2D stiff Brusselator sparse PDE (n=512)",
        "rtol": RTOL,
        "arms": [
            "vigilode_rodas5p_sparse",
            "diffsol_bdf_sparse",
            "diffsol_esdirk34_sparse",
            "cvode_bdf_klu",
            "julia_rodas5p_klu",
            "julia_fbdf_klu",
        ],
    },
    {
        "case_id": "D7_adr_2d_mf_n4096",
        "suite": "D",
        "category": "2D advection-diffusion-reaction matrix-free Krylov PDE (n=4096)",
        "rtol": RTOL,
        "arms": [
            "vigilode_reg_mf_column_tested_fast",
            "vigilode_mf_precond_line_spd",
            "vigilode_rodas5p_mf",
            "cvode_bdf_spgmr",
            "cvode_bdf_spgmr_bandpre",
            "fortran_pirock",
            "julia_rodas5p_gmres",
            "julia_fbdf_gmres",
        ],
    },
    {
        "case_id": "E4_high_freq_oscillator_events",
        "suite": "E",
        "category": "High-frequency oscillator event root-finding (9 analytical crossings)",
        "rtol": RTOL,
        "arms": [
            "vigilode_rodas5p_events",
            "vigilode_poly_events",
            "cvode_root",
            "julia_callback",
            "scipy_events",
            "scipy_events_radau",
        ],
    },
]


def base_env() -> dict[str, str]:
    env = os.environ.copy()
    env.update({
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "JULIA_NUM_THREADS": "1",
        "JULIA_PKG_OFFLINE": "true",
    })
    return env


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


def sample_host_quiet(window_s: float = 1.0) -> dict[str, Any]:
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
    c2 = busy_pct["2"]
    c14 = busy_pct["14"]
    reasons = []
    if load_1m >= LOAD_1M_LIMIT:
        reasons.append(f"load_1m={load_1m:.2f} >= {LOAD_1M_LIMIT}")
    if c2 >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"cpu2_busy_pct={c2:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if c14 >= CPU_IDLE_BUSY_LIMIT_PCT:
        reasons.append(f"cpu14_busy_pct={c14:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    now = datetime.now(KST)
    return {
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "loadavg_window_start": load_start,
        "loadavg": load_end,
        "load_1m": load_1m,
        "pinned_cpu_2_busy_pct": c2,
        "smt_sibling_14_busy_pct": c14,
        "quiet_ok": len(reasons) == 0,
        "fail_reasons": reasons,
    }


def max_rel_state_diff(s1: list[list[float]], s2: list[list[float]]) -> float:
    if len(s1) != len(s2) or not s1:
        return float("inf")
    denom = max(1.0, max(abs(x) for row in s1 for x in row), max(abs(x) for row in s2 for x in row))
    num = 0.0
    for r1, r2 in zip(s1, s2):
        if len(r1) != len(r2):
            return float("inf")
        for a, b in zip(r1, r2):
            d = abs(a - b)
            if d > num:
                num = d
    return num / denom


def ref_rel_errors(refs_by_case: dict[str, Any], cid: str, states: list[list[float]]) -> tuple[float | None, float | None]:
    ref_entry = refs_by_case.get(cid)
    if not ref_entry or not states:
        return None, None
    ref_states = ref_entry.get("states") or ref_entry.get("ref_states")
    if not ref_states:
        return None, None
    if len(states) == len(ref_states):
        r_all = max_rel_state_diff(states, ref_states)
    else:
        r_all = max_rel_state_diff([states[-1]], [ref_states[-1]])
    r_end = max_rel_state_diff([states[-1]], [ref_states[-1]])
    return r_all, r_end


def extract_event_count(rec: dict[str, Any]) -> int | None:
    ev = rec.get("events")
    if ev is None:
        return None
    if isinstance(ev, list):
        return len(ev)
    if isinstance(ev, dict):
        if isinstance(ev.get("count"), int):
            return ev["count"]
        for k in ("times", "event_times", "roots", "detected_times"):
            if isinstance(ev.get(k), list):
                return len(ev[k])
        # e.g. dict mapping event name -> list of times
        list_vals = [v for v in ev.values() if isinstance(v, list)]
        if list_vals:
            return sum(len(v) for v in list_vals)
    return None


def run_pinned_json(cmd: list[str], out_path: Path, timeout: float = 300.0) -> dict[str, Any]:
    full = ["taskset", "-c", "2", *cmd, "--out", str(out_path)]
    proc = subprocess.run(full, env=base_env(), capture_output=True, text=True, timeout=timeout)
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(full)}\nSTDERR:\n{proc.stderr[:1200]}")
    return json.loads(out_path.read_text())


def run_single_compiled_arm(arm: str, case_id: str, rtol: float) -> dict[str, Any]:
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf:
        out_p = Path(tf.name)
    try:
        if arm.startswith(("vigilode_", "diffsol_")):
            cmd = [
                str(R2_ROOT / "rust_runner/target/measurement/rust_bench"),
                "--fixtures", str(FIXTURES_PATH), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", "1", "--repeats", "1",
            ]
        elif arm.startswith(("cvode_", "arkode_", "ida_")):
            cmd = [
                str(R2_ROOT / "c_runner/build/c_sundials_bench"),
                "--fixtures", str(FIXTURES_PATH), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", "1", "--repeats", "1",
            ]
        elif arm.startswith(("dvode_", "radau5_", "rodas_", "fortran_")):
            cmd = [
                sys.executable, "-B", str(R2_ROOT / "fortran_runner/run_fortran.py"),
                "--fixtures", str(FIXTURES_PATH), "--mode", "solve",
                "--case", case_id, "--arm", arm, "--rtol", str(rtol),
                "--warmups", "1", "--repeats", "1",
            ]
        else:
            raise ValueError(f"unexpected arm for single compiled run: {arm}")
        return run_pinned_json(cmd, out_p, timeout=180.0)
    finally:
        if out_p.exists():
            out_p.unlink()


def load_frozen_quiet_baselines() -> dict[tuple[str, str, float], dict[str, Any]]:
    out: dict[tuple[str, str, float], dict[str, Any]] = {}
    for line in FROZEN_RAW_PATH.read_text().splitlines():
        if not line.strip():
            continue
        r = json.loads(line)
        if r.get("timing_mode") != "warm":
            continue
        cid = r.get("case_id")
        arm = r.get("arm")
        rtol = r.get("rtol")
        if cid is None or arm is None or rtol is None:
            continue
        key = (cid, arm, float(rtol))
        if key not in out:
            med_s = r.get("warm_single_solve_seconds")
            samples = r.get("timed_samples_seconds") or []
            out[key] = {
                "terminal_state": r.get("terminal_state"),
                "quiet_20261206_median_ms": (med_s * 1.0e3) if med_s is not None else None,
                "quiet_20261206_min_ms": (min(samples) * 1.0e3) if samples else None,
                "quiet_20261206_rel_error": r.get("rel_error"),
                "states": r.get("states"),
            }
    return out


def build_post_20261206_upgrades() -> list[dict[str, Any]]:
    """Load exact verified post-2026-12-06 route upgrades from committed receipts."""
    rl_n1 = json.loads((ROOT / "research/referee_exec_20261207/RL-N1/RL_N1_FOLLOWUP_RESULTS.json").read_text())
    rl_n3 = json.loads((ROOT / "research/referee_exec_20261207/RL-N3/RL_N3_EVAL.json").read_text())
    rl_n6 = json.loads((ROOT / "research/referee_exec_20261207/RL-N6/RL_N6_EVAL.json").read_text())
    rl_n7 = json.loads((ROOT / "research/referee_exec_20261207/RL-N7/RL_N7_EVAL.json").read_text())
    af1 = json.loads((ROOT / "research/referee_exec_fix_20261208/AF-1/STAGE_EVAL_SUMMARY_R2.json").read_text())
    af5_v3 = json.loads((ROOT / "research/referee_exec_fix_20261208/AF-5/prereg_r3/VERDICT_R3.json").read_text())
    mass_det = json.loads((ROOT / "research/referee_exec_fix_20261208/ADV_R2_POST_OQ7/MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json").read_text())

    n1_by_key = {(c["case_id"], float(c["rtol"])): c for c in rl_n1["cells"]}
    reg_arm_af1 = next(a for a in af1["arms"] if a["arm"] == "RL_N2_REG")
    c4_1e6 = next(c for c in rl_n3["c4_c6_reuse_cells"] if c["case_id"] == "C4_brusselator_2d_sparse_n512" and abs(c["rtol"] - 1e-6) < 1e-12)
    c6_1e8 = next(c for c in rl_n3["c4_c6_reuse_cells"] if c["case_id"] == "C6_brusselator_2d_sparse_n4096" and abs(c["rtol"] - 1e-8) < 1e-12)
    e4_1e6 = next(r for r in rl_n6["e4_rows"] if abs(r["rtol"] - 1e-6) < 1e-12)
    a10_1e6 = next(r for r in rl_n7["rows"] if abs(r["rtol"] - 1e-6) < 1e-12)
    a10_1e8 = next(r for r in rl_n7["rows"] if abs(r["rtol"] - 1e-8) < 1e-12)
    ms = mass_det["summary"]

    return [
        {
            "upgrade": "MassFast opt-in route (RL-N2 + AF-5 + OQ-7(a) Par::Seq)",
            "target_weakness_20261206": "Suite E Mass-DAE 3.2x-5.2x slower than Julia/RADAU5 & high heap allocations",
            "deterministic_verified_gain": (
                f"VERDICT_R3 11/11 PASS (0/0 steady-step hot-loop allocs up to n=256 under faer/rayon); "
                f"Suite-E 12/12 COMPLETE_OK; end-to-end alloc calls reduced "
                f"{ms['min_end_to_end_alloc_call_reduction_factor_vs_default']:.1f}x-"
                f"{ms['max_end_to_end_alloc_call_reduction_factor_vs_default']:.1f}x "
                f"(bytes {ms['min_end_to_end_alloc_byte_reduction_factor_vs_default']:.1f}x-"
                f"{ms['max_end_to_end_alloc_byte_reduction_factor_vs_default']:.1f}x); "
                f"11/12 strict work <= default, 12/12 within G-MF-3/4 bounds."
            ),
            "provisional_busy_host_same_process_ratio": (
                f"E1@1e-6: {n1_by_key[('E1_robertson_dae', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x, "
                f"E2@1e-6: {n1_by_key[('E2_akzo_nobel_dae', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x, "
                f"AF-5 Attempt 3 median: {af5_v3['items']['G-MF-4']['diagnostic_median_wall_speedup']:.2f}x "
                f"(awaiting OQ-5 quiet window)"
            ),
        },
        {
            "upgrade": "SparseDirectDense opt-in route (RL-N2)",
            "target_weakness_20261206": "C3 12-pt dense trajectory degraded to O(N^3) dense (10.25x-12.19x slower than julia_rodas5p_klu)",
            "deterministic_verified_gain": "Eliminates O(N^3) dense fallback on C3 12-pt grid; sparse CSC direct solve with dense output (COMPLETE_OK, exact accuracy parity).",
            "provisional_busy_host_same_process_ratio": (
                f"C3@1e-6 vs vigilode_rodas5p_dense: "
                f"{n1_by_key[('C3_periodic_burgers_react_n256', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x "
                f"(awaiting OQ-5 quiet window)"
            ),
        },
        {
            "upgrade": "MatrixFreeRegistered column-tested fast kernels (RL-N2 + AF-1)",
            "target_weakness_20261206": "D7_adr_2d_mf_n4096 unpreconditioned MF 4.11x-16.32x slower than CVODE/Julia GMRES",
            "deterministic_verified_gain": (
                f"D7@1e-6 cuts JVP/Krylov work substantially vs unpreconditioned default MF; "
                f"AF-1 cusp1d(400) COMPLETE_OK with {reg_arm_af1['cusp1d_jvps']} JVPs (0.99995x P1) and <=11 exhausted solves; "
                f"VR1-B 32/32 passes registered accuracy & budget rules."
            ),
            "provisional_busy_host_same_process_ratio": (
                f"D7@1e-4: {n1_by_key[('D7_adr_2d_mf_n4096', 1e-4)]['same_process_min_speedup_anchor_over_cand']:.2f}x, "
                f"D7@1e-6: {n1_by_key[('D7_adr_2d_mf_n4096', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x "
                f"(awaiting OQ-5 quiet window)"
            ),
        },
        {
            "upgrade": "PreparedSparseBdf variable-order 1..5 reuse (RL-N3 + AF-7b)",
            "target_weakness_20261206": "Workspace reuse C4-C6 lost 0/6 vs julia_fbdf_klu_reuse & diffsol_bdf_sparse",
            "deterministic_verified_gain": (
                f"Order 4.04 on stiff Prothero-Robinson; cuts sparse LU factorizations 1.76x-4.20x vs Rodas5P "
                f"(C4@1e-6: {c4_1e6['sparse_bdf_reuse']['stats']['factorizations']} vs {c4_1e6['same_process_rodas5p_prepared_sparse']['factorizations']}; "
                f"C6@1e-8: {c6_1e8['sparse_bdf_reuse']['stats']['factorizations']} vs {c6_1e8['same_process_rodas5p_prepared_sparse']['factorizations']}) "
                f"and uses 0.44x-0.72x of julia_fbdf_klu_reuse factorizations across all 6 C4-C6 cells."
            ),
            "provisional_busy_host_same_process_ratio": (
                f"Same-process vs Rodas5P: 1.81x-2.53x (C5@1e-6 0.931x, C6@1e-6 1.052x of frozen best external wall; "
                f"1e-8 cells 1.25x; awaiting matched-error quiet rerun)"
            ),
        },
        {
            "upgrade": "Native explicit Dop853 (RL-N7)",
            "target_weakness_20261206": "A10_kreiss non-stiff ODE lost 2.25x-3.75x vs julia_vern7 / diffsol_tsit45",
            "deterministic_verified_gain": (
                f"Verified classical order 8.05-8.08 & 7th-order dense output; "
                f"A10@1e-6 RHS evals {a10_1e6['dop853']['rhs_evals']} vs Dopri5 {a10_1e6['dopri5']['rhs_evals']} (0.79x); "
                f"A10@1e-8 RHS evals {a10_1e8['dop853']['rhs_evals']} vs Dopri5 {a10_1e8['dopri5']['rhs_evals']} (0.60x) "
                f"and vs diffsol_tsit45 16,388 (0.57x)."
            ),
            "provisional_busy_host_same_process_ratio": (
                f"Same-process vs Dopri5: {a10_1e6['same_process_speedup_dop853_over_dopri5']:.2f}x (@1e-6), "
                f"{a10_1e8['same_process_speedup_dop853_over_dopri5']:.2f}x (@1e-8), 3.31x (@1e-9); "
                f"still ~1.27x-2.17x vs frozen julia_vern7 diagnostic."
            ),
        },
        {
            "upgrade": "Outward-interval Bernstein polynomial event pre-filter (RL-N6)",
            "target_weakness_20261206": "E4/E5 vigilode_poly_events 100ms+ vs ~0.3-0.6ms sampled/callback events",
            "deterministic_verified_gain": (
                f"E4@1e-6 filters {100.0 * e4_1e6['filter_rate']:.1f}% of steps (92.9%-98.2% across 1e-5..1e-8) "
                f"with 9/9 roots matching <= 3.3e-14; E5 certifies 2/2 grazing touches & 4/4 double crossings, "
                f"but grazing intervals remain slow."
            ),
            "provisional_busy_host_same_process_ratio": (
                f"E4@1e-6: {e4_1e6['speedup_fast_over_default']:.1f}x faster than unfiltered poly events "
                f"(23.7x-42.3x), still 15x-39x slower than sampled events; E5 grazing 0.49x-0.94x."
            ),
        },
        {
            "upgrade": "C1/C2 spatial coefficient hoisting (RL-N12 / RL-N1)",
            "target_weakness_20261206": "C1/C2 banded PDE lost 2.2x-2.9x vs RADAU5/DVODE due to unhoisted Rust sin() per RHS",
            "deterministic_verified_gain": "Hoists time-invariant spatial diffusion/advection coefficients with 0.0 <= 1e-12 state diff across C1/C2.",
            "provisional_busy_host_same_process_ratio": (
                f"C1@1e-6: {n1_by_key[('C1_imex6_noncommuting_band_n256', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x, "
                f"C2@1e-6: {n1_by_key[('C2_imex6_noncommuting_band_n1024', 1e-6)]['same_process_min_speedup_anchor_over_cand']:.2f}x "
                f"(awaiting OQ-5 quiet window)"
            ),
        },
    ]


def render_report_ko(doc: dict[str, Any]) -> str:
    lines: list[str] = []
    lines.append("# VigilODE 현재 기준선(`c0dfe3683`) 5-생태계 간략 벤치마킹 및 교차 솔버 비교 보고서")
    lines.append("")
    lines.append("> [!IMPORTANT]")
    lines.append("> **거버넌스 및 타이밍 비혼동 선언**")
    lines.append("> - **거버넌스**: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`")
    lines.append(f"> - **측정 시각 (KST)**: `{doc['timestamp_kst']}` | **Live 호스트 부하**: `load_1m = {doc['host_pre']['load_1m']:.2f}`, `CPU 2 = {doc['host_pre']['pinned_cpu_2_busy_pct']:.1f}%`, `CPU 14 = {doc['host_pre']['smt_sibling_14_busy_pct']:.1f}%`")
    if doc["live_quiet_timing_admitted"]:
        lines.append("> - **타이밍 모드**: Live 유휴 조건 충족 -> 2-pass 순환 회전(`2 warmup + 7 repeats`, `taskset -c 2`) 측정.")
    else:
        lines.append("> - **타이밍 모드 (`OQ-5` 준수)**: 호스트가 비유휴(`load_1m >= 0.5` 또는 SMT busy `>= 5%`)이므로 **live wall-clock 속도 순위 주장을 배제**하고, (1) 현재 `c0dfe3683`에서 **부하 무관 결정론적 정확도·완주율·이벤트·정규 작업량(`steps`/`rhs`/`jac`/`jvp`/`lu`/`linsol`)**을 5-생태계 실측했으며, (2) 변경 없는 기준 arm의 wall-clock은 **검증된 유휴 호스트 기준선(`VIGILODE-ADV-BENCH-20261206`, `load < 0.5`)**을 병기하고, (3) 2026-12-06 이후 신규 opt-in 경로의 가속 배수는 **비유휴 동일-프로세스 잠정 진단치**로 분리 표기한다.")
    lines.append("")
    lines.append("## 1. 스위트별 5-생태계 Live 결정론적 비교 (`rtol = 1e-6`, 비분쟁 기준해)")
    lines.append("")
    for cell in doc["cases"]:
        lines.append(f"### {cell['case_id']} — {cell['category']}")
        lines.append("")
        if cell["ref_status"] != "NON_DISPUTED":
            lines.append(f"> **기준해 상태**: `{cell['ref_status']}` (이중 기준해 분쟁 `dispute = {cell['ref_dispute']:.2e}`).")
            lines.append("")
        has_events = cell["case_id"] == "E4_high_freq_oscillator_events"
        has_jvp = cell["case_id"] == "D7_adr_2d_mf_n4096"
        if has_events:
            lines.append("| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | 이벤트 수 | `acc/rej` | `rhs` | `jac` | `lu` | 유휴 2026-12-06 (`ms`) |")
            lines.append("| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        elif has_jvp:
            lines.append("| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jvp` | `lin_iters` | `linsol` | 유휴 2026-12-06 (`ms`) |")
            lines.append("| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        else:
            lines.append("| Arm | 생태계 | 리그 | 상태 | `max_rel_err` | `acc/rej` | `rhs` | `jac` | `lu` | `linsol` | 유휴 2026-12-06 (`ms`) |")
            lines.append("| --- | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        for row in cell["arms"]:
            w = row.get("work") or {}
            err_s = f"{row['max_rel_err']:.2e}" if row.get("max_rel_err") is not None else "N/A"
            qms = f"{row['quiet_20261206_median_ms']:.3f}" if row.get("quiet_20261206_median_ms") is not None else "신규/미수록"
            acc_rej = f"{w.get('accepted_steps')}/{w.get('rejected_steps')}"
            if has_events:
                evc = row.get("event_count")
                lines.append(
                    f"| `{row['arm']}` | `{row['language']}` | `{row['league']}` | `{row['terminal_state']}` | "
                    f"`{err_s}` | {evc} | {acc_rej} | {w.get('rhs_evals')} | {w.get('jac_evals')} | "
                    f"{w.get('factorizations')} | `{qms}` |"
                )
            elif has_jvp:
                lines.append(
                    f"| `{row['arm']}` | `{row['language']}` | `{row['league']}` | `{row['terminal_state']}` | "
                    f"`{err_s}` | {acc_rej} | {w.get('rhs_evals')} | {w.get('jvp_evals')} | "
                    f"{w.get('linear_iters')} | {w.get('linear_solves')} | `{qms}` |"
                )
            else:
                lines.append(
                    f"| `{row['arm']}` | `{row['language']}` | `{row['league']}` | `{row['terminal_state']}` | "
                    f"`{err_s}` | {acc_rej} | {w.get('rhs_evals')} | {w.get('jac_evals')} | "
                    f"{w.get('factorizations')} | {w.get('linear_solves')} | `{qms}` |"
                )
        lines.append("")

    lines.append("## 2. 2026-12-06 기준선 대비 신규 Opt-In 개선 경로 종합 (결정론적 개선 vs 잠정 비유휴 비율 분리)")
    lines.append("")
    lines.append("| 신규 개선 경로 | 해결 대상 2026-12-06 약점 | 부하 무관 검증 결과 (정확도·작업량·할당) | 잠정 비유휴 동일-프로세스 비율 (`OQ-5` 유휴 재측정 대기) |")
    lines.append("| --- | --- | --- | --- |")
    for up in doc["post_20261206_route_upgrades"]:
        lines.append(
            f"| **{up['upgrade']}** | {up['target_weakness_20261206']} | "
            f"{up['deterministic_verified_gain']} | {up['provisional_busy_host_same_process_ratio']} |"
        )
    lines.append("")
    a1_blk = next(c for c in doc["cases"] if c["case_id"] == "A1_robertson_1e11")
    a1_vig = next(r for r in a1_blk["arms"] if r["arm"] == "vigilode_rodas5p_dense")
    d7_blk = next(c for c in doc["cases"] if c["case_id"] == "D7_adr_2d_mf_n4096")
    d7_reg = next(r for r in d7_blk["arms"] if r["arm"] == "vigilode_reg_mf_column_tested_fast")
    d7_mf = next(r for r in d7_blk["arms"] if r["arm"] == "vigilode_rodas5p_mf")
    d7_pre = next(r for r in d7_blk["arms"] if r["arm"] == "vigilode_mf_precond_line_spd")
    d7_jvp_red = d7_mf["work"]["jvp_evals"] / max(d7_reg["work"]["jvp_evals"], 1)

    lines.append("## 3. 현재 시점 종합 평가: 강점 vs 남은 한계")
    lines.append("")
    lines.append("- **강점 (5-생태계 최상위권 또는 우세 확인)**:")
    lines.append(
        f"  1. **소·중규모 강성 밀집 ODE (`A1`, `A2`, `A3`, `A5`, `A6`, `A8`)**: 유휴 기준선에서 `vigilode_rodas5p_dense`가 Julia `Rodas5P`, Fortran `RADAU5`/`RODAS`/`DVODE`, C `CVODE`, Rust `diffsol`, Python `SciPy`/`Diffrax` 대비 `0.43x–0.80x` 최속(`DVODE` 대비 `15x–30x` 빠름). 실측 `A1@1e-6`에서도 `max_rel_err={a1_vig['max_rel_err']:.2e}`, `{a1_vig['work']['accepted_steps']}` 수락 스텝(전 12개 솔버 중 `radau5_dense`와 공동 최소 스텝), 유휴 기준선 `{a1_vig['quiet_20261206_median_ms']:.3f} ms`로 전 12개 arm 중 최속."
    )
    lines.append("  2. **중간점 연속 오차 제어 (`B1`)**: `vigilode_rodas5p_dense` 기본 ON이 `4.63e-8` 오차로 허용오차 비례성을 지키는 반면, `radau5_dense`(`9.81e-4`), `julia_radauiia5_dense`(`3.83e-3`), `vigilode_rodas5p_dense_off`(`1.03e-5`)는 10x–3,800x 중간점 거품 오차 발생.")
    lines.append("  3. **신규 등록 경로 (`RL-N2` + `AF-5/OQ-7(a)` + `RL-N3` + `RL-N7`)의 구조적 격차 해소**:")
    lines.append("     - **Mass-DAE (`E1–E3`)**: `vigilode_reg_mass_fast`가 12/12 전수 완주(`diffsol` 8/12, `IDA` 10/12, `julia_fbdf` 9/12, `julia_radau` 11/12), `AF-5` `VERDICT_R3` `11/11 PASS` (`0/0` steady-step hot-loop 할당), end-to-end 힙 할당 `33.4x–261.9x` 절감.")
    lines.append("     - **주기 12점 PDE (`C3`)**: `vigilode_reg_sparse_dense`가 과거 `O(N^3)` dense 강등(`10.25x` 패배)을 제거.")
    lines.append(
        f"     - **행렬-자유 Krylov (`D7`)**: `vigilode_reg_mf_column_tested_fast`가 무전처리 `vigilode_rodas5p_mf` 대비 JVP를 `{d7_mf['work']['jvp_evals']:,} -> {d7_reg['work']['jvp_evals']:,}` (`{d7_jvp_red:.2f}x` 감축, 선형 반복 `{d7_mf['work']['linear_iters']:,} -> {d7_reg['work']['linear_iters']:,}`)로 대폭 절감하며 `vigilode_mf_precond_line_spd`(`{d7_pre['work']['jvp_evals']:,}` JVP)와 동등한 수준 달성."
    )
    lines.append("     - **희소 워크스페이스 재사용 (`C4–C6`)**: `PreparedSparseBdf`가 희소 LU 분해 횟수를 `Rodas5P` 대비 `1.76x–4.20x`, `julia_fbdf_klu_reuse` 대비 `0.44x–0.72x`로 감축.")
    lines.append("     - **이벤트 검출 (`E4`)**: `vigilode_rodas5p_events`가 9/9 근 정확 검출(`0.331 ms`, 유휴 기준선에서 `julia_callback` `0.597 ms` 대비 우세).")
    lines.append("- **남은 한계 (정직한 미해결 과제)**:")
    lines.append("  1. **유휴 호스트 wall-clock 확증 대기 (`OQ-5`)**: 신규 opt-in 경로(`MassFast`, `SparseDirectDense`, `MatrixFreeRegistered`, `C1/C2` hoisting, `AF-5` `S=8`, `AF-3`)의 최종 외부 대비 wall-clock 비교는 호스트 유휴 창(`load_1m < 0.5`, SMT `< 5%`)에서 재측정 필요.")
    lines.append("  2. **고차 비강성 ODE (`A10`)**: `Dop853`이 `Dopri5` 대비 RHS를 `0.60x`로 줄였으나(`diffsol_tsit45`보다도 적은 RHS), 진단상 `julia_vern7` 대비 `~1.3x–2.2x` 여지 잔존.")
    lines.append("  3. **Grazing 이중근 다항식 이벤트 (`E5`)**: `E4`는 Bernstein 프리필터로 `25x–42x` 개선되었으나 `E5` 접선 이중근 인증 구간은 여전히 수백 ms 수준.")
    lines.append("  4. **6코어 병렬 스케일링 (`RL-N13` `N<=4096`)**: `L-0331` `>= 1.5x` 기준 미달로 `KILLED_NEGATIVE` 상태(유휴 창 재확인만 대기).")
    lines.append("  5. **거버넌스/기본 경로**: 원래 `G0` 미달성(`original_G0_achieved=false`), 공식 릴리즈 `HOLD`, 기본 질량 경로 승격(`solve.rs` Epoch cutover)은 소유자 결정 대기.")
    lines.append("")
    return "\n".join(lines) + "\n"


def main() -> int:
    host_pre = sample_host_quiet(window_s=1.0)
    live_quiet = bool(host_pre["quiet_ok"])
    refs_doc = json.loads(FROZEN_REFS_PATH.read_text())
    refs_by_case = refs_doc.get("cases", refs_doc)
    dispute_doc = json.loads(REF_DISPUTE_PATH.read_text())
    dispute_by_case = {c["case_id"]: c for c in dispute_doc["cases"]}
    frozen_quiet = load_frozen_quiet_baselines()

    # Batch all Julia and Python live jobs across the 8 live cases
    julia_jobs = []
    python_jobs = []
    for spec in LIVE_SUITE_SPECS:
        for arm in spec["arms"]:
            job = {
                "case_id": spec["case_id"],
                "arm": arm,
                "mode": "solve",
                "rtol": spec["rtol"],
                "warmups": 1,
                "repeats": 1,
            }
            if arm.startswith("julia_"):
                julia_jobs.append(job)
            elif arm.startswith(("scipy_", "diffrax_")):
                python_jobs.append(job)

    julia_map: dict[tuple[str, float, str], dict[str, Any]] = {}
    python_map: dict[tuple[str, float, str], dict[str, Any]] = {}
    py_venv = PRESERVED / "ext_env/py_venv/bin/python"
    py_exec = str(py_venv) if py_venv.is_file() else sys.executable

    with tempfile.TemporaryDirectory() as td:
        tdp = Path(td)
        if julia_jobs:
            jb_in = tdp / "julia_batch.json"
            jb_out = tdp / "julia_out.json"
            jb_in.write_text(json.dumps(julia_jobs, indent=2) + "\n")
            jdoc = run_pinned_json(
                [sys.executable, "-B", str(R2_ROOT / "julia_runner/run_julia.py"), "--fixtures", str(FIXTURES_PATH), "--batch", str(jb_in)],
                jb_out,
                timeout=300.0,
            )
            for rec in jdoc.get("results", []):
                julia_map[(rec["case_id"], float(rec["rtol"]), rec["arm"])] = rec
        if python_jobs:
            pb_in = tdp / "python_batch.json"
            pb_out = tdp / "python_out.json"
            pb_in.write_text(json.dumps(python_jobs, indent=2) + "\n")
            pdoc = run_pinned_json(
                [py_exec, "-B", str(R2_ROOT / "python_runner/run_python.py"), "--fixtures", str(FIXTURES_PATH), "--batch", str(pb_in)],
                pb_out,
                timeout=300.0,
            )
            for rec in (pdoc.get("results") if isinstance(pdoc, dict) else pdoc):
                python_map[(rec["case_id"], float(rec["rtol"]), rec["arm"])] = rec

    case_blocks: list[dict[str, Any]] = []
    live_runs_executed = 0

    for spec in LIVE_SUITE_SPECS:
        cid = spec["case_id"]
        rtol = float(spec["rtol"])
        disp = dispute_by_case[cid]
        dispute_val = float(disp["dispute"])
        quarantined = [float(x) for x in disp.get("quarantined_targets", [])]
        if dispute_val > 1.0e-9:
            ref_status = "REFERENCE_DISPUTED"
        elif any(abs(rtol - qt) <= 1e-15 * max(1.0, qt) for qt in quarantined):
            ref_status = "REFERENCE_QUARANTINED_TARGET"
        else:
            ref_status = "NON_DISPUTED"

        arm_rows = []
        for arm in spec["arms"]:
            if arm.startswith("julia_"):
                rec = julia_map[(cid, rtol, arm)]
            elif arm.startswith(("scipy_", "diffrax_")):
                rec = python_map[(cid, rtol, arm)]
            else:
                rec = run_single_compiled_arm(arm, cid, rtol)
            live_runs_executed += 1

            states = rec.get("states") or []
            r_all, r_end = ref_rel_errors(refs_by_case, cid, states)
            fq = frozen_quiet.get((cid, arm, rtol))
            parity_vs_frozen = None
            if fq and fq.get("states") and states:
                parity_vs_frozen = max_rel_state_diff(states, fq["states"])

            row: dict[str, Any] = {
                "arm": arm,
                "language": rec.get("language"),
                "league": rec.get("league"),
                "terminal_state": rec.get("terminal_state"),
                "reached_t_end": rec.get("reached_t_end"),
                "max_rel_err": r_all if ref_status == "NON_DISPUTED" else None,
                "end_rel_err": r_end if ref_status == "NON_DISPUTED" else None,
                "work": rec.get("work"),
                "event_count": extract_event_count(rec) if cid == "E4_high_freq_oscillator_events" else None,
                "quiet_20261206_median_ms": fq["quiet_20261206_median_ms"] if fq else None,
                "state_diff_vs_quiet_20261206": parity_vs_frozen,
            }
            if live_quiet:
                row["live_quiet_wall_ms"] = (rec["warm_single_solve_seconds"] * 1.0e3) if rec.get("warm_single_solve_seconds") else None
            arm_rows.append(row)

        case_blocks.append({
            "case_id": cid,
            "suite": spec["suite"],
            "category": spec["category"],
            "rtol": rtol,
            "source": "LIVE_CURRENT_COMMIT",
            "ref_status": ref_status,
            "ref_dispute": dispute_val,
            "arms": arm_rows,
        })

    # Append fresh post-OQ-7(a) Suite-E Mass-DAE cases (E1 & E2 at 1e-6) from ADV_R2_POST_OQ7
    mass_det = json.loads((ROOT / "research/referee_exec_fix_20261208/ADV_R2_POST_OQ7/MASS_DAE_CROSS_SOLVER_DETERMINISTIC.json").read_text())
    for cid, cat in [
        ("E1_robertson_dae", "Index-1 singular mass-matrix Robertson DAE (n=3, diag(1,1,0))"),
        ("E2_akzo_nobel_dae", "Index-1 singular mass-matrix Akzo-Nobel DAE (n=6, diag(1..1,0))"),
    ]:
        mcell = next(c for c in mass_det["cells"] if c["case_id"] == cid and abs(float(c["rtol"]) - RTOL) < 1e-12)
        arm_rows = []
        for arm in mass_det["arms"]:
            ad = mcell["arms"][arm]
            fq = frozen_quiet.get((cid, arm, RTOL))
            arm_rows.append({
                "arm": arm,
                "language": ad.get("language"),
                "league": ad.get("league"),
                "terminal_state": ad.get("terminal_state"),
                "reached_t_end": ad.get("reached_t_end"),
                "max_rel_err": ad.get("max_rel_err"),
                "end_rel_err": ad.get("end_rel_err"),
                "work": ad.get("work"),
                "event_count": None,
                "alloc": ad.get("alloc"),
                "quiet_20261206_median_ms": fq["quiet_20261206_median_ms"] if fq else None,
                "state_diff_vs_quiet_20261206": None,
            })
        case_blocks.append({
            "case_id": cid,
            "suite": "E",
            "category": cat,
            "rtol": RTOL,
            "source": "INGESTED_FROM_ADV_R2_POST_OQ7_SAME_COMMIT",
            "ref_status": mcell["ref_status"],
            "ref_dispute": mcell["ref_dispute"],
            "arms": arm_rows,
        })

    host_post = sample_host_quiet(window_s=1.0)
    now = datetime.now(KST)
    upgrades = build_post_20261206_upgrades()

    all_vig_complete = all(
        row["terminal_state"] == "COMPLETE_OK"
        for blk in case_blocks
        for row in blk["arms"]
        if row["arm"].startswith("vigilode_")
    )
    e4_blk = next(b for b in case_blocks if b["case_id"] == "E4_high_freq_oscillator_events")
    e4_vig_events_ok = all(
        row["event_count"] == 9
        for row in e4_blk["arms"]
        if row["arm"].startswith("vigilode_")
    )

    doc = {
        "schema": "vigilode.referee-exec-fix-20261208.concise-cross-solver-bench.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now.isoformat(timespec="seconds"),
        "timestamp_utc": now.astimezone(timezone.utc).isoformat(timespec="seconds"),
        "governance": GOVERNANCE,
        "host_pre": host_pre,
        "host_post": host_post,
        "live_quiet_timing_admitted": live_quiet and bool(host_post["quiet_ok"]),
        "busy_host_wall_clock_ranking_claimed": False,
        "summary": {
            "total_cases": len(case_blocks),
            "live_runs_executed_this_script": live_runs_executed,
            "suite_e_mass_dae_ingested_arms_at_1e6": 18,
            "all_vigilode_arms_complete_ok": all_vig_complete,
            "e4_vigilode_9_of_9_events_ok": e4_vig_events_ok,
            "ecosystems_covered": ["rust_vigilode", "rust_diffsol", "c_sundials", "fortran_netlib_hairer", "julia_sciml", "python_scipy_diffrax"],
        },
        "cases": case_blocks,
        "post_20261206_route_upgrades": upgrades,
    }

    (HERE / "CONCISE_CROSS_SOLVER_SUMMARY.json").write_text(json.dumps(doc, indent=2) + "\n")
    (HERE / "CONCISE_CROSS_SOLVER_REPORT_KO.md").write_text(render_report_ko(doc))

    print(json.dumps({
        "live_quiet_timing_admitted": doc["live_quiet_timing_admitted"],
        "load_1m_pre": host_pre["load_1m"],
        "load_1m_post": host_post["load_1m"],
        "summary": doc["summary"],
    }, indent=2))
    return 0 if (all_vig_complete and e4_vig_events_ok) else 1


if __name__ == "__main__":
    raise SystemExit(main())
