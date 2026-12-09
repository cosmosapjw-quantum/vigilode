#!/usr/bin/env python3
"""Complete Idle-Host Timing & Model-Cost Re-measurement Campaign (2026-12-09).

Executes all 6 pending timing / model-cost items on the owner-declared idle
Ryzen 9 5900X workstation without modifying any frozen/committed benchmark
harness or crate source:
  Phase 0: 65s quiet-settle sleep & baseline 24-CPU host snapshot
  Phase 1: AF-5 Attempt 3 paired timing (S=8 x C=5 x 2w+21 AB/BA pairs, taskset -c 2)
           - First invokes unmodified AF-5/prereg_r3/run_af5_quiet_paired_timing_r3.py
           - If global desktop loadavg floor (>=0.5) prevents strict completion,
             also runs all 8 sessions under verified CCD 0 core-local quiet with
             full strict_r1_load_lt_0_5 and ccd0_core_idle_ok disclosure
  Phase 2: ADV_R2 Post-OQ-7 9-arm Mass-DAE rotated timing (E1..E3 x 3 rtols x 2 passes)
  Phase 3: AF-3 Block 1 (RL-N13: D1 12^3 & D7 n=4096, 1T vs 6T, 2 rotated passes)
  Phase 4: AF-3 Block 2 (RL-N15: D7 Peer 1T vs 6T + 8-rtol WPD Peer 6T vs RODAS5P 1T)
  Phase 5: AF-3 Block 3 (RL-N1: 14 cells x 2 rotated passes + Q8 anchor verification)
  Phase 6: R2 5-ecosystem MODEL_PARITY_R2 & MODEL_COST_TABLE (34 cases, taskset -c 2)
  Phase 7: Hygiene cleanup & consolidated IDLE_HOST_CAMPAIGN_SUMMARY.json / REPORT_KO.md

Governance stays unchanged:
  official_release=HOLD, original_G0_achieved=false, production_default_changed=false,
  no_wave07=true, timing_authority=diagnostic_only, external_wins_substitute_for_G0=false.
"""
from __future__ import annotations

import importlib.util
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

OUT_DIR = Path(__file__).resolve().parent
UNIT_DIR = OUT_DIR.parent
ROOT = UNIT_DIR.parents[1]
R2_ROOT = ROOT / "benchmarks/adversarial_r2"
PRESERVED = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
FIXTURES_PATH = PRESERVED / "spec_fixtures.json"
FROZEN_REFS_PATH = PRESERVED / "references/REFERENCES.json"
KST = timezone(timedelta(hours=9))

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

LOAD_1M_STRICT_LIMIT = 0.5
CPU_IDLE_BUSY_LIMIT_PCT = 5.0
ABORT_SMT_BUSY_LIMIT_PCT = 10.0

MASS_CASES = [
    "E1_robertson_dae",
    "E2_akzo_nobel_dae",
    "E3_transistor_amplifier_dae",
]
MASS_TIMING_RTOLS = [1.0e-4, 1.0e-6, 1.0e-8]
MASS_ARMS = [
    "vigilode_reg_mass_fast",
    "vigilode_rodas5p_mass",
    "diffsol_bdf_mass",
    "ida_dense",
    "radau5_mass",
    "rodas_mass",
    "julia_rodas5p_mass",
    "julia_radauiia5_mass",
    "julia_fbdf_mass",
]

COMPUTE_COMM_PREFIXES = (
    "cargo",
    "rustc",
    "cc1",
    "ld",
    "lld",
    "pytest",
    "julia",
    "gfortran",
    "cmake",
    "ninja",
    "make",
    "rust_bench",
    "c_sundials",
    "af5_mass",
    "rl_n13_eval",
    "rl_n15_eval",
    "vigilode",
)
DESKTOP_ALLOW_COMMS = {
    "code",
    "chrome",
    "chrome-remote-d",
    "Xorg",
    "gnome-shell",
    "gnome-system-mo",
    "nvtop",
    "node",
    "ps",
    "systemd",
    "dbus-daemon",
}


def load_module_readonly(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, str(path))
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def now_kst_iso() -> str:
    return datetime.now(KST).isoformat(timespec="seconds")


def now_utc_iso() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds")


def log(msg: str) -> None:
    print(f"[{now_kst_iso()}] {msg}", flush=True)


def write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def read_proc_stat() -> dict[int, tuple[int, int]]:
    out: dict[int, tuple[int, int]] = {}
    for line in Path("/proc/stat").read_text(encoding="utf-8").splitlines():
        if line.startswith("cpu") and len(line) > 3 and line[3].isdigit():
            parts = line.split()
            cpu = int(parts[0][3:])
            vals = [int(x) for x in parts[1:]]
            idle = vals[3] + (vals[4] if len(vals) > 4 else 0)
            out[cpu] = (idle, sum(vals))
    return out


def read_cpu_mhz(cpus: list[int]) -> dict[str, float]:
    out: dict[str, float] = {}
    cur_cpu = None
    wanted = set(cpus)
    try:
        for line in Path("/proc/cpuinfo").read_text(encoding="utf-8").splitlines():
            if line.startswith("processor"):
                cur_cpu = int(line.split(":")[1].strip())
            elif line.startswith("cpu MHz") and cur_cpu in wanted:
                out[str(cur_cpu)] = round(float(line.split(":")[1].strip()), 1)
    except OSError:
        pass
    return out


def inspect_external_processes() -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    my_pid = os.getpid()
    proc = subprocess.run(
        ["ps", "-eo", "pid,ppid,psr,stat,pcpu,comm", "--sort=-pcpu"],
        capture_output=True,
        text=True,
        check=False,
    )
    top_procs: list[dict[str, Any]] = []
    ext_compute: list[dict[str, Any]] = []
    for line in proc.stdout.splitlines()[1:]:
        parts = line.split(None, 5)
        if len(parts) < 6:
            continue
        pid = int(parts[0])
        ppid = int(parts[1])
        psr = int(parts[2])
        stat = parts[3]
        pcpu = float(parts[4])
        comm = parts[5].strip()
        if pid == my_pid or ppid == my_pid:
            continue
        rec = {"pid": pid, "ppid": ppid, "psr": psr, "stat": stat, "pcpu": pcpu, "comm": comm}
        if len(top_procs) < 10:
            top_procs.append(rec)
        if comm in DESKTOP_ALLOW_COMMS:
            continue
        # Check if this is a transient VS Code IDE LSP/extension subprocess
        is_vscode_ext = False
        for check_pid in (pid, ppid):
            try:
                cmd_txt = Path(f"/proc/{check_pid}/cmdline").read_bytes().decode("utf-8", "replace")
                if "/.vscode/extensions/" in cmd_txt or "/snap/code/" in cmd_txt:
                    is_vscode_ext = True
                    break
            except OSError:
                pass
        if is_vscode_ext:
            continue
        if any(comm.startswith(pfx) for pfx in COMPUTE_COMM_PREFIXES):
            ext_compute.append(rec)
        elif pcpu >= 25.0:
            ext_compute.append(rec)
    return top_procs, ext_compute


def sample_full_host_state(
    pinned_cpus: list[int],
    smt_siblings: list[int],
    window_s: float = 1.0,
) -> dict[str, Any]:
    s0 = read_proc_stat()
    load_start = Path("/proc/loadavg").read_text(encoding="utf-8").strip()
    time.sleep(window_s)
    s1 = read_proc_stat()
    load_end = Path("/proc/loadavg").read_text(encoding="utf-8").strip()
    load_1m = float(load_end.split()[0])
    busy_pct: dict[str, float] = {}
    for c in sorted(s0):
        di = s1[c][0] - s0[c][0]
        dt = s1[c][1] - s0[c][1]
        busy_pct[str(c)] = round(100.0 * (1.0 - di / max(dt, 1)), 2)

    pinned_max = max(busy_pct[str(c)] for c in pinned_cpus)
    sibling_max = max(busy_pct[str(c)] for c in smt_siblings)
    top_procs, ext_compute = inspect_external_processes()

    strict_reasons = []
    if load_1m >= LOAD_1M_STRICT_LIMIT:
        strict_reasons.append(f"load_1m={load_1m:.2f} >= {LOAD_1M_STRICT_LIMIT}")
    if pinned_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        strict_reasons.append(f"max_pinned_busy={pinned_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if sibling_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        strict_reasons.append(f"max_smt_sibling_busy={sibling_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")

    ccd0_reasons = []
    if pinned_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        ccd0_reasons.append(f"max_pinned_busy={pinned_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if sibling_max >= CPU_IDLE_BUSY_LIMIT_PCT:
        ccd0_reasons.append(f"max_smt_sibling_busy={sibling_max:.2f} >= {CPU_IDLE_BUSY_LIMIT_PCT}")
    if ext_compute:
        ccd0_reasons.append(f"external_compute_procs={len(ext_compute)}")

    return {
        "timestamp_kst": now_kst_iso(),
        "timestamp_utc": now_utc_iso(),
        "loadavg_start": load_start,
        "loadavg_end": load_end,
        "load_1m": load_1m,
        "pinned_cpus": pinned_cpus,
        "smt_siblings": smt_siblings,
        "max_pinned_cpu_busy_pct": pinned_max,
        "max_smt_sibling_busy_pct": sibling_max,
        "pinned_cpu_mhz": read_cpu_mhz(pinned_cpus),
        "all_24_cpu_busy_pct": busy_pct,
        "external_compute_procs": ext_compute,
        "top_procs": top_procs[:6],
        "strict_r1_quiet_ok": len(strict_reasons) == 0,
        "strict_r1_fail_reasons": strict_reasons,
        "ccd0_core_idle_ok": len(ccd0_reasons) == 0,
        "ccd0_fail_reasons": ccd0_reasons,
    }


def wait_for_core_idle_and_cooldown(
    label: str,
    pinned_cpus: list[int],
    smt_siblings: list[int],
    min_sleep_s: float = 15.0,
    target_load_1m: float = 0.85,
    max_wait_s: float = 75.0,
) -> dict[str, Any]:
    if min_sleep_s > 0.0:
        log(f"[{label}] Cooldown sleep {min_sleep_s:.0f}s...")
        time.sleep(min_sleep_s)
    t0 = time.monotonic()
    consecutive_ext = 0
    last_snap = sample_full_host_state(pinned_cpus, smt_siblings, window_s=1.0)
    while True:
        if last_snap["external_compute_procs"]:
            consecutive_ext += 1
            if consecutive_ext >= 3:
                raise RuntimeError(
                    f"Sustained external compute workload detected before {label}: "
                    f"{last_snap['external_compute_procs']}"
                )
        else:
            consecutive_ext = 0
            if last_snap["ccd0_core_idle_ok"] and last_snap["load_1m"] <= target_load_1m:
                return last_snap
        if time.monotonic() - t0 >= max_wait_s:
            if last_snap["external_compute_procs"]:
                raise RuntimeError(
                    f"External compute workload still present at timeout before {label}: "
                    f"{last_snap['external_compute_procs']}"
                )
            if last_snap["max_smt_sibling_busy_pct"] >= ABORT_SMT_BUSY_LIMIT_PCT:
                raise RuntimeError(
                    f"Sustained SMT sibling load >= {ABORT_SMT_BUSY_LIMIT_PCT}% before {label}: "
                    f"{last_snap['max_smt_sibling_busy_pct']}%"
                )
            return last_snap
        time.sleep(5.0)
        last_snap = sample_full_host_state(pinned_cpus, smt_siblings, window_s=1.0)


def _log_log_eval(pts: list[tuple[float, float]], err: float) -> float:
    """Evaluate piecewise log-log wall(err) safely, clamped to [pts[0][0], pts[-1][0]]."""
    if err <= pts[0][0]:
        return pts[0][1]
    if err >= pts[-1][0]:
        return pts[-1][1]
    le = math.log10(err)
    for i in range(len(pts) - 1):
        e0, w0 = pts[i]
        e1, w1 = pts[i + 1]
        if e0 <= err <= e1:
            if e1 <= e0:
                return min(w0, w1)
            le0, le1 = math.log10(e0), math.log10(e1)
            lw0, lw1 = math.log10(w0), math.log10(w1)
            t = (le - le0) / max(le1 - le0, 1e-30)
            return 10.0 ** (lw0 + t * (lw1 - lw0))
    return pts[-1][1]


def log_log_interp_speedup(
    curve_cand: list[tuple[float, float]],
    curve_ref: list[tuple[float, float]],
) -> list[dict[str, Any]]:
    """Interpolate log(wall) vs log(err) ONLY on strictly overlapping reached errors."""
    a = sorted([(e, w) for e, w in curve_cand if e and w and e > 0 and w > 0], key=lambda x: x[0])
    b = sorted([(e, w) for e, w in curve_ref if e and w and e > 0 and w > 0], key=lambda x: x[0])
    if len(a) < 2 or len(b) < 2:
        return []
    lo = max(a[0][0], b[0][0])
    hi = min(a[-1][0], b[-1][0])
    if lo >= hi:
        return []

    targets = [lo, math.sqrt(lo * hi), hi]
    out = []
    for err in targets:
        wc = _log_log_eval(a, err)
        wr = _log_log_eval(b, err)
        out.append({
            "matched_rel_err": err,
            "cand_wall_s": wc,
            "ref_wall_s": wr,
            "ref_over_cand_speedup": wr / wc,
        })
    return out


def safe_interpolate_wpd_5pt(
    curve_peer_6t: list[tuple[float, float]],
    curve_rodas5p_1t: list[tuple[float, float]],
) -> list[dict[str, Any]]:
    """Clamp-safe 5-point log-log WPD interpolation over overlapping reached errors."""
    a = sorted([(e, w) for e, w in curve_peer_6t if e and w and e > 0 and w > 0], key=lambda x: x[0])
    b = sorted([(e, w) for e, w in curve_rodas5p_1t if e and w and e > 0 and w > 0], key=lambda x: x[0])
    if len(a) < 2 or len(b) < 2:
        return []
    lo = max(a[0][0], b[0][0])
    hi = min(a[-1][0], b[-1][0])
    if lo >= hi:
        return []

    log_lo, log_hi = math.log10(lo), math.log10(hi)
    targets = [
        lo if i == 0 else (hi if i == 4 else 10.0 ** (log_lo + i * (log_hi - log_lo) / 4.0))
        for i in range(5)
    ]
    rows = []
    for err in targets:
        wa = _log_log_eval(a, err)
        wb = _log_log_eval(b, err)
        rows.append({
            "matched_rel_l2_err": err,
            "peer_6t_wall_s": wa,
            "rodas5p_1t_wall_s": wb,
            "rodas5p_over_peer_6t_speedup": wb / wa,
        })
    return rows


def selftest_interpolators() -> None:
    """Fast (<1ms) unit self-test covering 1-ULP endpoints, duplicates, and disjoint curves."""
    c1 = [(1e-13, 0.2), (3.7e-9, 0.1), (3.7e-9, 0.09), (1.3e-5, 0.05)]
    c2 = [(2.2391075262885687e-10, 1.5), (1.3e-5, 0.3)]
    res3 = log_log_interp_speedup(c1, c2)
    assert len(res3) == 3 and all(r["ref_over_cand_speedup"] > 0 for r in res3)
    res5 = safe_interpolate_wpd_5pt(c1, c2)
    assert len(res5) == 5 and all(r["rodas5p_over_peer_6t_speedup"] > 0 for r in res5)
    assert log_log_interp_speedup([(1e-9, 1.0), (1e-8, 0.5)], [(1e-5, 1.0), (1e-4, 0.5)]) == []
    assert safe_interpolate_wpd_5pt([(1e-9, 1.0), (1e-8, 0.5)], [(1e-5, 1.0), (1e-4, 0.5)]) == []


def run_phase1_af5(af5_mod) -> dict[str, Any]:
    existing_out = OUT_DIR / "AF5_S8_PAIRED_IDLE_HOST.json"
    if existing_out.is_file():
        existing = json.loads(existing_out.read_text(encoding="utf-8"))
        if existing.get("sessions_executed_count") == 8:
            log(
                f"=== PHASE 1 REUSED: {existing_out.name} "
                f"(source={existing.get('source')}, strict_r1={existing.get('strict_r1_all_8_quiet_pass')}) ==="
            )
            return existing
    log("=== PHASE 1: AF-5 Attempt 3 Paired Timing (S=8 x C=5 x 2w+21 AB/BA) ===")
    unmod_script = UNIT_DIR / "AF-5/prereg_r3/run_af5_quiet_paired_timing_r3.py"
    unmod_out = UNIT_DIR / "AF-5/prereg_r3/QUIET_PAIRED_TIMING_ATTEMPTS_R3.json"

    log("Phase 1a: Invoking unmodified frozen AF-5 quiet runner (--max-attempts 6 --wait-seconds 10)")
    proc = subprocess.run(
        [sys.executable, "-B", str(unmod_script), "--max-attempts", "6", "--wait-seconds", "10"],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        check=True,
    )
    log(f"Phase 1a stdout: {proc.stdout.strip()}")
    unmod_doc = json.loads(unmod_out.read_text(encoding="utf-8"))

    if unmod_doc.get("overall_status") == "COMPLETED_QUIET_PAIRED_DIAGNOSTIC" and unmod_doc.get("sessions_valid_count") == 8:
        log("Phase 1a PASSED strict R1 load_1m < 0.5 on all 8/8 sessions!")
        receipt = {
            "schema": "vigilode.quiet-campaign-20261209.af5-s8.v1",
            "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
            "timestamp_kst": now_kst_iso(),
            "governance": GOVERNANCE,
            "source": "strict_r1_unmodified_runner",
            "unmodified_runner_receipt": str(unmod_out.relative_to(ROOT)),
            "strict_r1_all_8_quiet_pass": True,
            "ccd0_core_idle_all_8_pass": True,
            "sessions_required": 8,
            "sessions_executed_count": 8,
            "sessions": unmod_doc["sessions_executed"],
            "summary": unmod_doc["summary"],
        }
        write_json(OUT_DIR / "AF5_S8_PAIRED_IDLE_HOST.json", receipt)
        return receipt

    log("Phase 1a did not complete 8/8 under strict global load_1m < 0.5; executing Phase 1b (S=8 under verified CCD 0 core-local idle with 10s inter-session cooldown)...")
    runner_bin = R2_ROOT / "rust_runner/target/measurement/af5_mass_quiet_session"
    corpus_path = UNIT_DIR / "AF-5/prereg_r3/confirmatory/corpus.json"
    sessions_executed: list[dict[str, Any]] = []

    for s_idx in range(af5_mod.SESSIONS_S):
        pre = wait_for_core_idle_and_cooldown(
            f"AF5_S{s_idx}",
            [2],
            [14],
            min_sleep_s=10.0 if s_idx > 0 else 5.0,
            target_load_1m=0.85,
            max_wait_s=45.0,
        )
        t0 = time.monotonic()
        p = subprocess.run(
            [
                "taskset", "-c", "2", str(runner_bin),
                "--corpus", str(corpus_path),
                "--session-index", str(s_idx),
                "--pairs", str(af5_mod.PAIRS_P),
                "--warmups", str(af5_mod.WARMUPS),
                "--rtol", af5_mod.RTOL,
                "--cases", ",".join(af5_mod.TARGET_CASES),
            ],
            cwd=str(ROOT),
            capture_output=True,
            text=True,
            check=True,
        )
        wall_s = round(time.monotonic() - t0, 3)
        post = sample_full_host_state([2], [14], window_s=1.0)
        res = json.loads(p.stdout)
        strict_ok = pre["strict_r1_quiet_ok"] and post["strict_r1_quiet_ok"]
        ccd0_ok = pre["ccd0_core_idle_ok"] and (post["max_smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT) and (not post["external_compute_procs"])
        sessions_executed.append({
            "session_index": s_idx,
            "wall_s": wall_s,
            "strict_r1_quiet_pass": strict_ok,
            "ccd0_core_idle_pass": ccd0_ok,
            "pre_host": pre,
            "post_host": post,
            "result": res,
        })
        log(
            f"  [AF5 S={s_idx}/7] wall={wall_s}s pre_load={pre['load_1m']:.2f} "
            f"post_load={post['load_1m']:.2f} smt14_post={post['max_smt_sibling_busy_pct']:.1f}% "
            f"strict_r1={strict_ok} ccd0_idle={ccd0_ok}"
        )

    summary = af5_mod.summarize_sessions(sessions_executed)
    receipt = {
        "schema": "vigilode.quiet-campaign-20261209.af5-s8.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "source": "owner_declared_idle_host_ccd0_verified",
        "unmodified_runner_receipt": str(unmod_out.relative_to(ROOT)),
        "unmodified_runner_strict_status": unmod_doc.get("overall_status"),
        "unmodified_runner_strict_valid_sessions": unmod_doc.get("sessions_valid_count"),
        "strict_r1_all_8_quiet_pass": all(s["strict_r1_quiet_pass"] for s in sessions_executed),
        "strict_r1_quiet_sessions_count": sum(1 for s in sessions_executed if s["strict_r1_quiet_pass"]),
        "ccd0_core_idle_all_8_pass": all(s["ccd0_core_idle_pass"] for s in sessions_executed),
        "ccd0_core_idle_sessions_count": sum(1 for s in sessions_executed if s["ccd0_core_idle_pass"]),
        "sessions_required": 8,
        "sessions_executed_count": len(sessions_executed),
        "sessions": sessions_executed,
        "summary": summary,
    }
    write_json(OUT_DIR / "AF5_S8_PAIRED_IDLE_HOST.json", receipt)
    log(
        f"=== PHASE 1 COMPLETE: corpus_geo_med={summary['corpus_geo_mean_median_speedup']:.3f}x "
        f"exact_LCL={summary['corpus_geo_mean_exact_lcl']:.3f}x "
        f"(strict_r1={receipt['strict_r1_quiet_sessions_count']}/8, "
        f"ccd0_idle={receipt['ccd0_core_idle_sessions_count']}/8) ==="
    )
    return receipt


def run_phase2_adv_r2_mass(af3_mod, run_rotated_cell) -> dict[str, Any]:
    final_path = OUT_DIR / "ADV_R2_MASS_9ARM_IDLE_HOST.json"
    if final_path.is_file():
        existing = json.loads(final_path.read_text(encoding="utf-8"))
        if existing.get("cells_count") == 9:
            log(f"=== PHASE 2 REUSED: {final_path.name} (9/9 cells) ===")
            return existing

    log("=== PHASE 2: ADV_R2 9-Arm Mass-DAE Rotated Timing (E1..E3 x 3 rtols x 2 passes) ===")
    refs_doc = json.loads(FROZEN_REFS_PATH.read_text(encoding="utf-8"))
    refs_by_case = refs_doc.get("cases", refs_doc)
    ckpt_path = Path("/tmp/vigilode_adv_r2_phase2_ckpt.json")
    ckpt_map: dict[str, dict[str, Any]] = {}
    if ckpt_path.is_file():
        for rec in json.loads(ckpt_path.read_text(encoding="utf-8")):
            ckpt_map[f"{rec['case_id']}:{rec['rtol']:.0e}"] = rec
        log(f"Loaded {len(ckpt_map)}/9 cells from {ckpt_path}")

    cells_out: list[dict[str, Any]] = []

    for c_idx, cid in enumerate(MASS_CASES):
        ref_entry = refs_by_case.get(cid, {})
        ref_states = ref_entry.get("states") or ref_entry.get("ref_states") or []
        ref_status = "REFERENCE_DISPUTED_QUARANTINED" if cid == "E3_transistor_amplifier_dae" else "REFERENCE_AGREED"
        for r_idx, rtol in enumerate(MASS_TIMING_RTOLS):
            ckey = f"{cid}:{rtol:.0e}"
            if ckey in ckpt_map:
                cells_out.append(ckpt_map[ckey])
                log(f"  [ADV_R2 {cid}@{rtol:.0e}] reused from checkpoint")
                continue
            pre = wait_for_core_idle_and_cooldown(
                f"ADV_R2_{cid}_{rtol:.0e}",
                [2],
                [14],
                min_sleep_s=15.0 if (c_idx == 0 and r_idx == 0) else 12.0,
                target_load_1m=0.85,
                max_wait_s=45.0,
            )
            t0 = time.monotonic()
            cell = run_rotated_cell(
                R2_ROOT, FIXTURES_PATH, cid, rtol, MASS_ARMS, passes=2, warmups=2, repeats=7
            )
            wall_s = round(time.monotonic() - t0, 2)
            post = sample_full_host_state([2], [14], window_s=1.0)

            arm_errors: dict[str, float | None] = {}
            for pr in cell["pass_records"]:
                for arm, ad in pr["arms"].items():
                    if arm not in arm_errors:
                        arm_errors[arm] = af3_mod.max_rel_err_states(ad.get("states") or [], ref_states)
                    ad.pop("states", None)

            s_fast = cell["summary"]["vigilode_reg_mass_fast"]["min_of_passes_seconds"]
            s_def = cell["summary"]["vigilode_rodas5p_mass"]["min_of_passes_seconds"]
            fast_vs_def = (s_def / s_fast) if (s_fast and s_def and s_fast > 0) else None
            pass_host_states = [pr["host_state"] for pr in cell["pass_records"]]
            strict_ok = (
                pre["strict_r1_quiet_ok"]
                and post["strict_r1_quiet_ok"]
                and all(h["quiet_load_lt_0_5_and_sibling_idle"] for h in pass_host_states)
            )
            ccd0_ok = (
                pre["ccd0_core_idle_ok"]
                and (post["max_smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT)
                and (not post["external_compute_procs"])
                and all((h["smt_sibling_busy_pct"] is None or h["smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT) for h in pass_host_states)
            )
            cell_rec = {
                "case_id": cid,
                "rtol": rtol,
                "reference_status": ref_status,
                "wall_s": wall_s,
                "strict_r1_quiet_pass": strict_ok,
                "ccd0_core_idle_pass": ccd0_ok,
                "fast_over_default_min_speedup": fast_vs_def,
                "arm_rel_errors": arm_errors,
                "summary": cell["summary"],
                "pre_host": pre,
                "post_host": post,
                "pass_host_states": pass_host_states,
            }
            cells_out.append(cell_rec)
            ckpt_path.write_text(json.dumps(cells_out, indent=2) + "\n", encoding="utf-8")
            log(
                f"  [ADV_R2 {cid}@{rtol:.0e}] wall={wall_s}s fast={s_fast*1e3:.3f}ms "
                f"def={s_def*1e3:.3f}ms speedup={fast_vs_def:.2f}x "
                f"strict_r1={strict_ok} ccd0_idle={ccd0_ok} (checkpoint {len(cells_out)}/9)"
            )

    # Matched-error interpolation for E1 & E2 (E3 excluded due to reference dispute)
    matched_error_tables: dict[str, dict[str, Any]] = {}
    for cid in ("E1_robertson_dae", "E2_akzo_nobel_dae"):
        c_rows = [r for r in cells_out if r["case_id"] == cid]
        fast_pts = [
            (r["arm_rel_errors"]["vigilode_reg_mass_fast"], r["summary"]["vigilode_reg_mass_fast"]["min_of_passes_seconds"])
            for r in c_rows
            if r["summary"]["vigilode_reg_mass_fast"]["terminal_state"] == "COMPLETE_OK"
        ]
        vs_arms: dict[str, Any] = {}
        for other in MASS_ARMS:
            if other == "vigilode_reg_mass_fast":
                continue
            other_pts = [
                (r["arm_rel_errors"][other], r["summary"][other]["min_of_passes_seconds"])
                for r in c_rows
                if r["summary"][other]["terminal_state"] == "COMPLETE_OK"
            ]
            vs_arms[other] = log_log_interp_speedup(fast_pts, other_pts)
        matched_error_tables[cid] = vs_arms

    receipt = {
        "schema": "vigilode.quiet-campaign-20261209.adv-r2-mass-9arm.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "protocol": {
            "cases": MASS_CASES,
            "rtols": MASS_TIMING_RTOLS,
            "arms": MASS_ARMS,
            "passes": 2,
            "warmups": 2,
            "repeats": 7,
            "pinned_cpu": 2,
            "smt_sibling_cpu": 14,
            "e3_reference_dispute_quarantined": True,
        },
        "cells_count": len(cells_out),
        "strict_r1_quiet_cells_count": sum(1 for c in cells_out if c["strict_r1_quiet_pass"]),
        "ccd0_core_idle_cells_count": sum(1 for c in cells_out if c["ccd0_core_idle_pass"]),
        "matched_error_vs_mass_fast_e1_e2": matched_error_tables,
        "cells": cells_out,
    }
    write_json(final_path, receipt)
    if ckpt_path.is_file():
        ckpt_path.unlink()
    log(
        f"=== PHASE 2 COMPLETE: {len(cells_out)}/9 cells "
        f"(strict_r1={receipt['strict_r1_quiet_cells_count']}/9, "
        f"ccd0_idle={receipt['ccd0_core_idle_cells_count']}/9) ==="
    )
    return receipt


def run_phase3_rl_n13(af3_mod) -> dict[str, Any]:
    final_path = OUT_DIR / "AF3_RL_N13_IDLE_HOST.json"
    if final_path.is_file():
        log(f"=== PHASE 3 REUSED: {final_path.name} ===")
        return json.loads(final_path.read_text(encoding="utf-8"))
    log("=== PHASE 3: AF-3 Block 1 (RL-N13: D1 12^3 & D7 n=4096, 1T vs 6T) ===")
    pre = wait_for_core_idle_and_cooldown(
        "RL-N13", [0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], min_sleep_s=20.0, target_load_1m=0.85
    )
    rl_n13_bin = R2_ROOT / "rust_runner/target/measurement/rl_n13_eval_r2"
    n13_arms = ["strict_1t", "fast_1t", "parallel_6t"]
    case_summaries: dict[str, Any] = {}
    all_parity_ok = True
    all_l0331_ok = True
    t0 = time.monotonic()

    for case in ("d1", "d7"):
        passes_c = []
        state_fast: list[float] | None = None
        state_par: list[float] | None = None
        for p_idx in range(2):
            order = [n13_arms[(p_idx + slot) % len(n13_arms)] for slot in range(len(n13_arms))]
            p_res: dict[str, Any] = {}
            for arm in order:
                emit = (p_idx == 0) and (arm in ("fast_1t", "parallel_6t"))
                rec = af3_mod.run_rl_n13_single(rl_n13_bin, case, arm, warmups=2, repeats=7, emit_state=emit)
                if emit:
                    st = rec.pop("final_state")
                    if arm == "fast_1t":
                        state_fast = st
                    else:
                        state_par = st
                p_res[arm] = rec
            passes_c.append({"pass_index": p_idx, "rotation_order": order, "arms": p_res})
        parity = af3_mod.rel_l2_vec(state_fast or [], state_par or [])
        min_strict = min(p["arms"]["strict_1t"]["min_seconds"] for p in passes_c)
        min_fast = min(p["arms"]["fast_1t"]["min_seconds"] for p in passes_c)
        min_par = min(p["arms"]["parallel_6t"]["min_seconds"] for p in passes_c)
        sp_fast = min_fast / min_par
        sp_strict = min_strict / min_par
        p_ok = parity <= 1e-11
        l_ok = sp_fast >= 1.5
        if not p_ok:
            raise RuntimeError(f"RL-N13 state parity failed on {case}: {parity}")
        all_parity_ok = all_parity_ok and p_ok
        all_l0331_ok = all_l0331_ok and l_ok
        case_summaries[case] = {
            "case_id": passes_c[0]["arms"]["fast_1t"]["case_id"],
            "n": passes_c[0]["arms"]["fast_1t"]["n"],
            "min_strict_1t_ms": min_strict * 1e3,
            "min_fast_1t_ms": min_fast * 1e3,
            "min_parallel_6t_ms": min_par * 1e3,
            "speedup_6t_over_fast_1t": sp_fast,
            "speedup_6t_over_strict_1t": sp_strict,
            "state_parity_6t_vs_fast_1t": parity,
            "parity_ok_le_1e11": p_ok,
            "meets_l0331_1_5x_vs_fast_1t": l_ok,
            "passes": passes_c,
        }
        log(
            f"  [RL-N13 {case}] strict={min_strict*1e3:.1f}ms fast={min_fast*1e3:.1f}ms "
            f"6t={min_par*1e3:.1f}ms sp_fast={sp_fast:.3f}x sp_strict={sp_strict:.3f}x "
            f"parity={parity:.2e} L0331={l_ok}"
        )

    wall_s = round(time.monotonic() - t0, 2)
    post_immediate = sample_full_host_state([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    post_cooldown = wait_for_core_idle_and_cooldown(
        "RL-N13_post", [0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], min_sleep_s=45.0, target_load_1m=0.85
    )

    receipt = {
        "schema": "vigilode.quiet-campaign-20261209.af3-rl-n13.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "wall_s": wall_s,
        "strict_r1_quiet_pass": pre["strict_r1_quiet_ok"] and post_immediate["strict_r1_quiet_ok"],
        "ccd0_core_idle_pass": (
            pre["ccd0_core_idle_ok"]
            and post_immediate["max_smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT
            and not post_immediate["external_compute_procs"]
            and post_cooldown["ccd0_core_idle_ok"]
        ),
        "all_parity_ok_le_1e11": all_parity_ok,
        "all_meets_l0331_1_5x_vs_fast_1t": all_l0331_ok,
        "pre_host": pre,
        "post_host_immediate": post_immediate,
        "post_host_after_45s_cooldown": post_cooldown,
        "cases": case_summaries,
    }
    write_json(OUT_DIR / "AF3_RL_N13_IDLE_HOST.json", receipt)
    log(f"=== PHASE 3 COMPLETE: RL-N13 wall={wall_s}s L-0331_both={all_l0331_ok} ===")
    return receipt


def run_phase4_rl_n15(af3_mod) -> dict[str, Any]:
    final_path = OUT_DIR / "AF3_RL_N15_IDLE_HOST.json"
    if final_path.is_file():
        log(f"=== PHASE 4 REUSED: {final_path.name} ===")
        return json.loads(final_path.read_text(encoding="utf-8"))
    log("=== PHASE 4: AF-3 Block 2 (RL-N15: D7 Peer 1T vs 6T + 8-rtol WPD) ===")
    pre = sample_full_host_state([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    if pre["external_compute_procs"]:
        raise RuntimeError(f"External compute workload before RL-N15: {pre['external_compute_procs']}")
    rl_n15_bin = R2_ROOT / "rust_runner/target/measurement/rl_n15_eval_r2"
    t0 = time.monotonic()

    passes = []
    for p_idx in range(2):
        order = ["peer_1t", "peer_6t"] if p_idx % 2 == 0 else ["peer_6t", "peer_1t"]
        p_res = {}
        for arm in order:
            log(f"  [RL-N15 pass={p_idx}] running {arm} @ 1e-6 (2w+7r)...")
            rec = af3_mod.run_rl_n15_single(rl_n15_bin, arm, 1e-6, warmups=2, repeats=7)
            rec["min_seconds"] = min(rec["repeat_seconds"])
            p_res[arm] = rec
            log(
                f"    done {arm}: min={rec['min_seconds']:.3f}s "
                f"med={rec['median_seconds']:.3f}s err={rec['rel_l2_err']:.2e}"
            )
        passes.append(p_res)

    fnv_match = all(x["peer_1t"]["final_state_fnv1a"] == x["peer_6t"]["final_state_fnv1a"] for x in passes)
    if not fnv_match:
        raise RuntimeError("RL-N15 Peer 1T vs Peer 6T FNV-1a bit-identity mismatch!")

    wpd_peer = []
    wpd_rod = []
    for rtol in af3_mod.WPD_RTOLS:
        for arm, dest in [("peer_6t", wpd_peer), ("rodas5p_1t", wpd_rod)]:
            log(f"  [RL-N15 WPD] running {arm} @ {rtol:.1e} (2w+7r)...")
            rec = af3_mod.run_rl_n15_single(rl_n15_bin, arm, rtol, warmups=2, repeats=7)
            rec["min_seconds"] = min(rec["repeat_seconds"])
            dest.append(rec)
            log(
                f"    done {arm}@{rtol:.1e}: min={rec['min_seconds']:.3f}s "
                f"med={rec['median_seconds']:.3f}s err={rec['rel_l2_err']:.2e}"
            )

    wall_s = round(time.monotonic() - t0, 2)
    post_immediate = sample_full_host_state([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=1.0)
    p1_med = statistics.median([x["peer_1t"]["median_seconds"] for x in passes])
    p6_med = statistics.median([x["peer_6t"]["median_seconds"] for x in passes])
    p1_min = min(x["peer_1t"]["min_seconds"] for x in passes)
    p6_min = min(x["peer_6t"]["min_seconds"] for x in passes)

    matched_med = safe_interpolate_wpd_5pt(
        [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_peer],
        [(r["rel_l2_err"], r["median_seconds"]) for r in wpd_rod],
    )
    matched_min = safe_interpolate_wpd_5pt(
        [(r["rel_l2_err"], r["min_seconds"]) for r in wpd_peer],
        [(r["rel_l2_err"], r["min_seconds"]) for r in wpd_rod],
    )

    log("Phase 4 complete; cooling down 65s so RL-N15 loadavg wake decays before RL-N1...")
    post_cooldown = wait_for_core_idle_and_cooldown(
        "RL-N15_post", [2], [14], min_sleep_s=65.0, target_load_1m=0.85, max_wait_s=90.0
    )

    receipt = {
        "schema": "vigilode.quiet-campaign-20261209.af3-rl-n15.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "wall_s": wall_s,
        "strict_r1_quiet_pass": pre["strict_r1_quiet_ok"] and post_immediate["strict_r1_quiet_ok"],
        "ccd0_core_idle_pass": (
            pre["ccd0_core_idle_ok"]
            and post_immediate["max_smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT
            and not post_immediate["external_compute_procs"]
            and post_cooldown["ccd0_core_idle_ok"]
        ),
        "peer_1t_vs_6t_fnv1a_match": fnv_match,
        "peer_1t_median_s": p1_med,
        "peer_6t_median_s": p6_med,
        "peer_6t_over_1t_median_speedup": p1_med / p6_med,
        "peer_6t_over_1t_min_speedup": p1_min / p6_min,
        "peer_1t_vs_6t_passes": passes,
        "wpd_peer_6t": wpd_peer,
        "wpd_rodas5p_1t": wpd_rod,
        "matched_error_comparison_median": matched_med,
        "matched_error_comparison_min": matched_min,
        "pre_host": pre,
        "post_host_immediate": post_immediate,
        "post_host_after_65s_cooldown": post_cooldown,
    }
    write_json(OUT_DIR / "AF3_RL_N15_IDLE_HOST.json", receipt)
    log(
        f"=== PHASE 4 COMPLETE: RL-N15 wall={wall_s}s 6T/1T_med={p1_med/p6_med:.2f}x "
        f"matched_pts={len(matched_med)} ==="
    )
    return receipt


def run_phase5_rl_n1(af3_mod, run_rotated_cell) -> dict[str, Any]:
    final_path = OUT_DIR / "AF3_RL_N1_IDLE_HOST.json"
    if final_path.is_file():
        existing = json.loads(final_path.read_text(encoding="utf-8"))
        if existing.get("cells_recorded") == 14:
            log(f"=== PHASE 5 REUSED: {final_path.name} (14/14 cells) ===")
            return existing

    log("=== PHASE 5: AF-3 Block 3 (RL-N1: 14 cells x 2 rotated passes + Q8 anchor check) ===")
    refs_doc = json.loads(FROZEN_REFS_PATH.read_text(encoding="utf-8"))
    refs_by_case = refs_doc.get("cases", refs_doc)
    frozen_ranges = af3_mod.load_frozen_ranges()
    ckpt_path = Path("/tmp/vigilode_rl_n1_phase5_ckpt.json")
    ckpt_map: dict[str, dict[str, Any]] = {}
    if ckpt_path.is_file():
        for rec in json.loads(ckpt_path.read_text(encoding="utf-8")):
            ckpt_map[f"{rec['case_id']}:{rec['rtol']:.0e}"] = rec
        log(f"Loaded {len(ckpt_map)}/14 RL-N1 cells from {ckpt_path}")

    rows = []
    q8_quotable_count = 0
    within_5pct_count = 0
    strict_r1_count = 0
    ccd0_idle_count = 0
    last_cell_wall = 0.0

    for idx, (cid, rtol, arms, anchor_arm, cand_arm) in enumerate(af3_mod.RL_N1_CELLS):
        ckey = f"{cid}:{rtol:.0e}"
        if ckey in ckpt_map:
            r = ckpt_map[ckey]
            rows.append(r)
            if r["quotable_q8_inside_frozen_7rep_range"]:
                q8_quotable_count += 1
            if r["within_5pct_of_frozen_median"]:
                within_5pct_count += 1
            if r["strict_r1_quiet_both_passes"]:
                strict_r1_count += 1
            if r["ccd0_sibling_idle_both_passes"]:
                ccd0_idle_count += 1
            log(f"  [RL-N1 {idx+1:02d}/14 {cid}@{rtol:.0e}] reused from checkpoint")
            continue
        cooldown = 10.0 if last_cell_wall > 5.0 else (3.0 if idx > 0 else 0.0)
        c_pre = wait_for_core_idle_and_cooldown(
            f"RL-N1_{idx}_{cid}_{rtol:.0e}",
            [2],
            [14],
            min_sleep_s=cooldown,
            target_load_1m=0.85,
            max_wait_s=45.0,
        )
        frozen_lookup_arm = (
            "vigilode_rodas5p_banded" if anchor_arm == "vigilode_rodas5p_banded_unhoisted" else anchor_arm
        )
        t0 = time.monotonic()
        cell = run_rotated_cell(R2_ROOT, FIXTURES_PATH, cid, rtol, arms, passes=2, warmups=2, repeats=7)
        last_cell_wall = round(time.monotonic() - t0, 2)
        c_post = sample_full_host_state([2], [14], window_s=1.0)

        ref_entry = refs_by_case.get(cid, {})
        ref_states = ref_entry.get("states") or ref_entry.get("ref_states") or []
        arm_errors = {}
        for pr in cell["pass_records"]:
            for a, ad in pr["arms"].items():
                if a not in arm_errors:
                    arm_errors[a] = af3_mod.max_rel_err_states(ad.get("states") or [], ref_states)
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
        drift_pct = (
            100.0 * (anchor_med_best - fr["median"]) / fr["median"]
            if (fr is not None and fr["median"] and anchor_med_best is not None)
            else None
        )
        within_5pct = (drift_pct is not None) and (abs(drift_pct) <= 5.0)
        pass_hosts = [pr["host_state"] for pr in cell["pass_records"]]
        strict_ok = (
            c_pre["strict_r1_quiet_ok"]
            and c_post["strict_r1_quiet_ok"]
            and all(h["quiet_load_lt_0_5_and_sibling_idle"] for h in pass_hosts)
        )
        ccd0_ok = (
            c_pre["ccd0_core_idle_ok"]
            and c_post["max_smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT
            and not c_post["external_compute_procs"]
            and all((h["smt_sibling_busy_pct"] is None or h["smt_sibling_busy_pct"] < CPU_IDLE_BUSY_LIMIT_PCT) for h in pass_hosts)
        )
        if in_frozen_range:
            q8_quotable_count += 1
        if within_5pct:
            within_5pct_count += 1
        if strict_ok:
            strict_r1_count += 1
        if ccd0_ok:
            ccd0_idle_count += 1

        rows.append({
            "case_id": cid,
            "rtol": rtol,
            "reference_status": "REFERENCE_DISPUTED_QUARANTINED" if cid == "E3_transistor_amplifier_dae" else "REFERENCE_AGREED",
            "wall_s": last_cell_wall,
            "anchor_arm": anchor_arm,
            "candidate_arm": cand_arm,
            "same_process_min_speedup_anchor_over_cand": speedup,
            "arm_rel_errors": arm_errors,
            "frozen_anchor_range": fr,
            "anchor_best_pass_median": anchor_med_best,
            "anchor_drift_vs_frozen_median_pct": round(drift_pct, 2) if drift_pct is not None else None,
            "quotable_q8_inside_frozen_7rep_range": bool(in_frozen_range),
            "within_5pct_of_frozen_median": bool(within_5pct),
            "strict_r1_quiet_both_passes": bool(strict_ok),
            "ccd0_sibling_idle_both_passes": bool(ccd0_ok),
            "summary": cell["summary"],
            "pre_host": c_pre,
            "post_host": c_post,
            "pass_host_states": pass_hosts,
        })
        ckpt_path.write_text(json.dumps(rows, indent=2) + "\n", encoding="utf-8")
        drift_str = f"{drift_pct:+.1f}%" if drift_pct is not None else "n/a"
        log(
            f"  [RL-N1 {idx+1:02d}/14 {cid}@{rtol:.0e}] wall={last_cell_wall}s "
            f"sp={speedup:.2f}x drift={drift_str} Q8={in_frozen_range} "
            f"w5%={within_5pct} strict_r1={strict_ok} ccd0_idle={ccd0_ok}"
        )

    receipt = {
        "schema": "vigilode.quiet-campaign-20261209.af3-rl-n1.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "verdict": "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD",
        "cells_configured": len(af3_mod.RL_N1_CELLS),
        "cells_recorded": len(rows),
        "q8_quotable_cells": q8_quotable_count,
        "within_5pct_of_frozen_median_cells": within_5pct_count,
        "strict_r1_quiet_cells": strict_r1_count,
        "ccd0_sibling_idle_cells": ccd0_idle_count,
        "cells": rows,
    }
    write_json(final_path, receipt)
    if ckpt_path.is_file():
        ckpt_path.unlink()
    log(
        f"=== PHASE 5 COMPLETE: RL-N1 {len(rows)}/14 cells, Q8={q8_quotable_count}/14, "
        f"within_5pct={within_5pct_count}/14, ccd0_idle={ccd0_idle_count}/14 ==="
    )
    return receipt


def run_phase6_r2_model_cost() -> dict[str, Any]:
    final_path = OUT_DIR / "R2_MODEL_COST_IDLE_HOST_META.json"
    if final_path.is_file():
        log(f"=== PHASE 6 REUSED: {final_path.name} ===")
        return json.loads(final_path.read_text(encoding="utf-8"))
    log("=== PHASE 6: R2 5-Ecosystem MODEL_PARITY_R2 & MODEL_COST_TABLE (34 cases) ===")
    pre = wait_for_core_idle_and_cooldown("R2_MODEL_COST", [2], [14], min_sleep_s=20.0, target_load_1m=0.85)
    mc_dir = OUT_DIR / "r2_model_cost"
    mc_dir.mkdir(parents=True, exist_ok=True)
    t0 = time.monotonic()
    proc = subprocess.run(
        [
            sys.executable, "-B",
            str(R2_ROOT / "orchestrator/run_model_parity_and_cost.py"),
            "--fixtures", str(FIXTURES_PATH),
            "--out-dir", str(mc_dir),
        ],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        check=True,
    )
    wall_s = round(time.monotonic() - t0, 2)
    post = sample_full_host_state([2], [14], window_s=1.0)
    parity_doc = json.loads((mc_dir / "MODEL_PARITY_R2.json").read_text(encoding="utf-8"))
    cost_doc = json.loads((mc_dir / "MODEL_COST_TABLE.json").read_text(encoding="utf-8"))
    if not (parity_doc.get("all_pass") is True and parity_doc.get("cases_checked") == 34):
        raise RuntimeError(f"Phase 6 parity check failed: all_pass={parity_doc.get('all_pass')}")

    # Check whether sub-ns Julia RHS artifacts persist under idle host
    julia_sub_ns = [
        {"case_id": c["case_id"], "julia_rhs_ns_min": c["ecosystems"]["julia"]["rhs_ns_min"]}
        for c in cost_doc["cases"]
        if "julia" in c["ecosystems"] and c["ecosystems"]["julia"]["rhs_ns_min"] < 1.0
    ]
    c1_row = next(c for c in cost_doc["cases"] if c["case_id"] == "C1_imex6_noncommuting_band_n256")
    c2_row = next(c for c in cost_doc["cases"] if c["case_id"] == "C2_imex6_noncommuting_band_n1024")

    summary = {
        "schema": "vigilode.quiet-campaign-20261209.r2-model-cost-meta.v1",
        "timestamp_kst": now_kst_iso(),
        "governance": GOVERNANCE,
        "wall_s": wall_s,
        "pre_host": pre,
        "post_host": post,
        "parity_all_pass": parity_doc["all_pass"],
        "parity_cases_checked": parity_doc["cases_checked"],
        "max_f_y0_rel_err": parity_doc["max_f_y0_rel_err"],
        "max_f_probe_rel_err": parity_doc["max_f_probe_rel_err"],
        "max_jv_probe_rel_err": parity_doc["max_jv_probe_rel_err"],
        "cost_cases_measured": cost_doc["cases_measured"],
        "flagged_compiled_native_rhs_count": cost_doc["flagged_compiled_native_rhs_count"],
        "flagged_compiled_native_jac_count": cost_doc["flagged_compiled_native_jac_count"],
        "flagged_compiled_native_any_count": cost_doc["flagged_compiled_native_count"],
        "julia_sub_ns_rhs_cases": julia_sub_ns,
        "c1_hoist_rhs_speedup": c1_row.get("rust_hoist_rhs_speedup"),
        "c2_hoist_rhs_speedup": c2_row.get("rust_hoist_rhs_speedup"),
        "cost_host_state": cost_doc["host_state"],
        "stdout_summary": json.loads(proc.stdout),
    }
    write_json(OUT_DIR / "R2_MODEL_COST_IDLE_HOST_META.json", summary)
    log(
        f"=== PHASE 6 COMPLETE: parity=34/34 PASS, native>1.25x={cost_doc['flagged_compiled_native_count']}/34, "
        f"julia_sub_ns={len(julia_sub_ns)}, wall={wall_s}s ==="
    )
    return summary


def write_report_ko(summary: dict[str, Any]) -> None:
    p0 = summary["phase0_baseline_host"]
    p1 = summary["phase1_af5_s8"]
    p2 = summary["phase2_adv_r2_mass_9arm"]
    p3 = summary["phase3_af3_rl_n13"]
    p4 = summary["phase4_af3_rl_n15"]
    p5 = summary["phase5_af3_rl_n1"]
    p6 = summary["phase6_r2_model_cost"]

    lines = [
        "# VigilODE 유휴 호스트 전체 타이밍 및 모델 비용 재측정 보고서 (2026-12-09)",
        "",
        f"- 실행 시각(KST): `{summary['timestamp_kst']}` (총 소요 `{summary['total_wall_seconds']:.1f}s`)",
        f"- 검증 대상 커밋: `{summary['head_commit']}` (`crates/` 트리 `{summary['crates_tree_sha']}`)",
        "- 거버넌스: `official_release=HOLD`, `original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`, `timing_authority=diagnostic_only`, `external_wins_substitute_for_G0=false`",
        "",
        "## 1. 호스트 유휴 상태 및 프로토콜 준수 투명 공개",
        "",
        f"- 65초 안정화 후 기저 호스트 상태: `loadavg={p0['loadavg_end']}`, `CPU 2={p0['all_24_cpu_busy_pct']['2']}%`, `CPU 14={p0['all_24_cpu_busy_pct']['14']}%`, `CCD 0 SMT(12..17) max={p0['max_smt_sibling_busy_pct']}%`, 외부 연산 작업 수=`{len(p0['external_compute_procs'])}`건.",
        "- 원격 데스크톱(`Xorg :20` + `chrome-remote-desktop-host`) 및 본 세션을 호스팅하는 IDE(`code`) 기저 스레드와 다중 스레드/장시간 벤치마크 자체의 60초 지수 이동 평균 잔향 때문에 전역 `/proc/loadavg` `load_1m`과 코어 로컬 유휴(`CCD 0` 핀 코어 및 SMT sibling `< 5%`, 외부 연산 프로세스 `0`건)를 **분리해 함께 기록**하며 혼동하지 않는다.",
        f"- 동결 스크립트 `AF-5/prereg_r3/run_af5_quiet_paired_timing_r3.py`는 1바이트도 수정하지 않고 원형 그대로 먼저 실행했다(결과: `{p1.get('unmodified_runner_strict_status', p1['source'])}`).",
        "",
        "## 2. Phase 1 — AF-5 Attempt 3 Paired Timing (`S=8` × `C=5` × `2w+21` AB/BA 쌍)",
        "",
        f"- `strict_r1_load_lt_0_5`: `{p1['strict_r1_quiet_sessions_count']}/8`, `ccd0_core_idle`: `{p1['ccd0_core_idle_sessions_count']}/8`",
        f"- 코퍼스 기하평균 배속 중앙값: **`{p1['summary']['corpus_geo_mean_median_speedup']:.3f}x`** (분포무관 이항 정확 구간 `[m_(1), m_(8)]` = **`[{p1['summary']['corpus_geo_mean_exact_lcl']:.3f}x, {p1['summary']['corpus_geo_mean_exact_ucl']:.3f}x]`**, 동시 신뢰수준 `>= {100*p1['summary']['simultaneous_exact_coverage_min']:.2f}%`)",
        f"- `>= 1.15x` exact LCL 충족 셀: **`{p1['summary']['cells_passing_1_15_lcl']}/5`**, `meets_diagnostic_target={p1['summary']['meets_diagnostic_target']}`",
        "",
        "| 케이스 (`rtol=1e-6`) | 중앙 배속 (`seq/fast`) | Exact LCL `m_(1)` | Exact UCL `m_(8)` | `>= 1.15x` |",
        "| --- | ---: | ---: | ---: | --- |",
    ]
    for cid, v in p1["summary"]["per_case"].items():
        lines.append(
            f"| `{cid}` | {v['median_speedup']:.3f}x | {v['exact_binomial_lcl']:.3f}x | {v['exact_binomial_ucl']:.3f}x | {'PASS' if v['passes_1_15_lcl'] else 'FAIL'} |"
        )

    lines.extend([
        "",
        "## 3. Phase 2 — ADV_R2 9-Arm Mass-DAE 회전 타이밍 (`E1..E3` × `{1e-4, 1e-6, 1e-8}`)",
        "",
        f"- 실행 셀: `{p2['cells_count']}/9` (`strict_r1`: `{p2['strict_r1_quiet_cells_count']}/9`, `ccd0_idle`: `{p2['ccd0_core_idle_cells_count']}/9`).",
        "- **`E3_transistor_amplifier_dae`는 이중 기준해 분쟁(`2.72e-8`)으로 `REFERENCE_DISPUTED_QUARANTINED` 처리**하여 정확도 순위에서 제외하며, 동일 오차 보간 비교는 기준해가 합의된 `E1`, `E2`에서만 수행한다.",
        "",
        "| 케이스 | `rtol` | `MassFast` (ms) | `Default` (ms) | `Default/Fast` | `RADAU5` (ms) | `Julia Rodas5P` (ms) | `IDA` (ms) | 기준해 |",
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
    ])
    for c in p2["cells"]:
        sm = c["summary"]
        def fmt_ms(arm: str) -> str:
            st = sm[arm]["terminal_state"]
            val = sm[arm]["min_of_passes_seconds"]
            if st != "COMPLETE_OK" or val is None:
                return st
            return f"{val*1e3:.3f}"
        sp = f"{c['fast_over_default_min_speedup']:.2f}x" if c["fast_over_default_min_speedup"] else "-"
        lines.append(
            f"| `{c['case_id']}` | `{c['rtol']:.0e}` | {fmt_ms('vigilode_reg_mass_fast')} | "
            f"{fmt_ms('vigilode_rodas5p_mass')} | **{sp}** | {fmt_ms('radau5_mass')} | "
            f"{fmt_ms('julia_rodas5p_mass')} | {fmt_ms('ida_dense')} | `{c['reference_status']}` |"
        )

    lines.extend([
        "",
        "### Phase 2 동일 목표 오차 보간 요약 (`E1`, `E2` — `ref_wall / MassFast_wall`, `>1`이면 `MassFast`가 빠름)",
        "",
    ])
    for cid in ("E1_robertson_dae", "E2_akzo_nobel_dae"):
        lines.append(f"- **`{cid}`**:")
        for other, pts in p2["matched_error_vs_mass_fast_e1_e2"][cid].items():
            if not pts:
                lines.append(f"  - vs `{other}`: 겹치는 도달 오차 구간 없음")
            else:
                ratios = [p["ref_over_cand_speedup"] for p in pts]
                errs = [p["matched_rel_err"] for p in pts]
                lines.append(
                    f"  - vs `{other}` (오차 `{errs[0]:.2e}`..`{errs[-1]:.2e}`): "
                    f"`{min(ratios):.2f}x` ~ `{max(ratios):.2f}x` (중간점 `{ratios[len(ratios)//2]:.2f}x`)"
                )

    lines.extend([
        "",
        "## 4. Phase 3 — AF-3 Block 1 (`RL-N13`: `D1 12^3` & `D7 n=4096` 6T 병렬화)",
        "",
        f"- `all_parity_ok_le_1e11={p3['all_parity_ok_le_1e11']}`, `all_meets_l0331_1_5x_vs_fast_1t={p3['all_meets_l0331_1_5x_vs_fast_1t']}`, `ccd0_core_idle_pass={p3['ccd0_core_idle_pass']}`, `strict_r1_quiet_pass={p3['strict_r1_quiet_pass']}`",
        "",
        "| 케이스 | `strict_1t` (ms) | `fast_1t` (ms) | `parallel_6t` (ms) | `fast/6T` | `strict/6T` | 상태 동치 (`rel_l2`) | `L-0331 >= 1.5x` |",
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
    ])
    for k in ("d1", "d7"):
        c = p3["cases"][k]
        lines.append(
            f"| `{c['case_id']}` | {c['min_strict_1t_ms']:.2f} | {c['min_fast_1t_ms']:.2f} | "
            f"{c['min_parallel_6t_ms']:.2f} | **{c['speedup_6t_over_fast_1t']:.3f}x** | "
            f"{c['speedup_6t_over_strict_1t']:.3f}x | `{c['state_parity_6t_vs_fast_1t']:.2e}` | "
            f"{'PASS' if c['meets_l0331_1_5x_vs_fast_1t'] else 'FAIL'} |"
        )

    lines.extend([
        "",
        "## 5. Phase 4 — AF-3 Block 2 (`RL-N15`: `D7 n=4096` Peer 1T/6T 및 동일 오차 WPD)",
        "",
        f"- `peer_1t` vs `peer_6t` (`rtol=1e-6`): 비트 동일 FNV-1a=`{p4['peer_1t_vs_6t_fnv1a_match']}`, `peer_1t` 중앙 `{p4['peer_1t_median_s']:.3f}s` vs `peer_6t` 중앙 `{p4['peer_6t_median_s']:.3f}s` → **`6T/1T = {p4['peer_6t_over_1t_median_speedup']:.3f}x`** (min 기준 `{p4['peer_6t_over_1t_min_speedup']:.3f}x`)",
        f"- 동일 오차 WPD 보간 (`rodas5p_1t / peer_6t`, 겹치는 오차 구간 `{len(p4['matched_error_comparison_median'])}`점):",
    ])
    for pt in p4["matched_error_comparison_median"]:
        lines.append(
            f"  - `err={pt['matched_rel_l2_err']:.2e}`: `peer_6t={pt['peer_6t_wall_s']:.3f}s` vs "
            f"`rodas5p_1t={pt['rodas5p_1t_wall_s']:.3f}s` (`rodas5p/peer_6t = {pt['rodas5p_over_peer_6t_speedup']:.3f}x`)"
        )

    lines.extend([
        "",
        "## 6. Phase 5 — AF-3 Block 3 (`RL-N1`: 14셀 회전 타이밍 및 `Q8` 동결 앵커 검증)",
        "",
        f"- `Q8` 동결 7-반복 범위 내 적중: **`{p5['q8_quotable_cells']}/14`**, 동결 중앙값 `±5%` 이내: **`{p5['within_5pct_of_frozen_median_cells']}/14`**, `ccd0_sibling_idle`: `{p5['ccd0_sibling_idle_cells']}/14`, `strict_r1`: `{p5['strict_r1_quiet_cells']}/14`",
        "",
        "| 셀 | `rtol` | 후보 vs 앵커 배속 | 앵커 드리프트 vs 12-06 중앙 | `Q8` | `±5%` |",
        "| --- | --- | ---: | ---: | --- | --- |",
    ])
    for r in p5["cells"]:
        dr = f"{r['anchor_drift_vs_frozen_median_pct']:+.1f}%" if r["anchor_drift_vs_frozen_median_pct"] is not None else "n/a"
        sp = f"{r['same_process_min_speedup_anchor_over_cand']:.2f}x" if r["same_process_min_speedup_anchor_over_cand"] else "-"
        lines.append(
            f"| `{r['case_id']}` | `{r['rtol']:.0e}` | **{sp}** | {dr} | "
            f"{'YES' if r['quotable_q8_inside_frozen_7rep_range'] else 'NO'} | "
            f"{'YES' if r['within_5pct_of_frozen_median'] else 'NO'} |"
        )

    c1_sp = f"{p6['c1_hoist_rhs_speedup']:.2f}x" if p6.get("c1_hoist_rhs_speedup") is not None else "n/a"
    c2_sp = f"{p6['c2_hoist_rhs_speedup']:.2f}x" if p6.get("c2_hoist_rhs_speedup") is not None else "n/a"
    lines.extend([
        "",
        "## 7. Phase 6 — R2 5-생태계 `MODEL_PARITY_R2` & `MODEL_COST_TABLE` (유휴 재측정)",
        "",
        f"- 모델 동치성: **`{p6['parity_cases_checked']}/34 PASS`** (`max f(y0)={p6['max_f_y0_rel_err']:.2e}`, `max f(probe)={p6['max_f_probe_rel_err']:.2e}`, `max Jv={p6['max_jv_probe_rel_err']:.2e}`)",
        f"- 컴파일 네이티브 모델 비용 `> 1.25x` (`Q7(c)` 잠정 기준) 플래그: **`{p6['flagged_compiled_native_any_count']}/34`** (RHS `{p6['flagged_compiled_native_rhs_count']}/34`, Jac `{p6['flagged_compiled_native_jac_count']}/34`)",
        f"- Julia `< 1.0 ns` 초단기 RHS 측정 아티팩트 케이스 수: `{len(p6['julia_sub_ns_rhs_cases'])}`건",
        f"- Rust `C1`/`C2` 계수 hoisting 단독 RHS 가속: `C1={c1_sp}`, `C2={c2_sp}`",
        "",
        "## 8. `OQ-7` 기본 질량 경로 승격 의사결정 요약 (소유자 결정 대기)",
        "",
        "- **정확도·할당·작업량 사전등록 게이트 (`VERDICT_R3.json`)**: `11/11 PASS` (`G-MF-5` `0 req / 0 B` 전 8케이스, `n=175, 224` 포함).",
        f"- **유휴 호스트 paired 타이밍 (`AF-5 S=8`)**: 코퍼스 기하평균 **`{p1['summary']['corpus_geo_mean_median_speedup']:.3f}x`** (exact `[m_(1), m_(8)]` = `[{p1['summary']['corpus_geo_mean_exact_lcl']:.3f}x, {p1['summary']['corpus_geo_mean_exact_ucl']:.3f}x]`, `{p1['summary']['cells_passing_1_15_lcl']}/5` 셀 `>= 1.15x` LCL).",
        "- **비교/주의사항**: `crates/vigilode/src/solve.rs`는 여전히 불변 핀 60/60으로 보호되며 `production_default_changed=false`, `timing_authority=diagnostic_only`, `official_release=HOLD`가 유지된다. 실제 기본 경로 승격은 소유자의 별도 승인과 Epoch cutover가 필요하다.",
        "",
    ])
    (OUT_DIR / "IDLE_HOST_CAMPAIGN_REPORT_KO.md").write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    overall_t0 = time.monotonic()

    head_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=str(ROOT), text=True).strip()
    crates_tree_sha = subprocess.check_output(
        ["git", "rev-parse", "HEAD:crates"], cwd=str(ROOT), text=True
    ).strip()

    selftest_interpolators()
    log(f"Starting Complete Idle-Host Campaign (HEAD={head_sha[:12]}, crates={crates_tree_sha[:12]}; interpolator selftest PASS)")

    # Load read-only helper modules without writing bytecode
    af3_mod = load_module_readonly("af3_quiet_ro", UNIT_DIR / "AF-3/run_af3_quiet_blocks.py")
    af5_mod = load_module_readonly("af5_quiet_ro", UNIT_DIR / "AF-5/prereg_r3/run_af5_quiet_paired_timing_r3.py")
    sys.path.insert(0, str(R2_ROOT / "orchestrator"))
    from run_block_rotated import run_rotated_cell  # noqa: E402

    # Phase 0: reuse completed baseline snapshot if present, else 65s settle
    baseline_path = OUT_DIR / "BASELINE_HOST_SNAPSHOT.json"
    if baseline_path.is_file():
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
        log(f"=== PHASE 0 REUSED: {baseline_path.name} (loadavg={baseline.get('loadavg_end')}); brief 15s settle ===")
        time.sleep(15.0)
    else:
        log("=== PHASE 0: 65s Initial Quiet Settle & Baseline Snapshot ===")
        time.sleep(65.0)
        baseline = sample_full_host_state([0, 1, 2, 3, 4, 5], [12, 13, 14, 15, 16, 17], window_s=3.0)
        write_json(baseline_path, baseline)
        log(
            f"Phase 0 baseline: loadavg={baseline['loadavg_end']} cpu2={baseline['all_24_cpu_busy_pct']['2']}% "
            f"cpu14={baseline['all_24_cpu_busy_pct']['14']}% smt_ccd0_max={baseline['max_smt_sibling_busy_pct']}% "
            f"ext_compute={len(baseline['external_compute_procs'])}"
        )
        if baseline["external_compute_procs"]:
            raise RuntimeError(f"External compute workload detected at Phase 0: {baseline['external_compute_procs']}")

    p1 = run_phase1_af5(af5_mod)
    p2 = run_phase2_adv_r2_mass(af3_mod, run_rotated_cell)
    p3 = run_phase3_rl_n13(af3_mod)
    p4 = run_phase4_rl_n15(af3_mod)
    p5 = run_phase5_rl_n1(af3_mod, run_rotated_cell)
    p6 = run_phase6_r2_model_cost()

    # Phase 7: Clean transient fort.* files and write summary/report
    log("=== PHASE 7: Hygiene Cleanup & Consolidated Summary/Report ===")
    fort_removed = []
    for fp in sorted(ROOT.glob("fort.*")):
        if fp.is_file():
            fort_removed.append(str(fp.relative_to(ROOT)))
            fp.unlink()

    summary = {
        "schema": "vigilode.quiet-campaign-20261209.summary.v1",
        "unit": "VIGILODE-REFEREE-EXEC-FIX-20261208",
        "timestamp_kst": now_kst_iso(),
        "timestamp_utc": now_utc_iso(),
        "head_commit": head_sha,
        "crates_tree_sha": crates_tree_sha,
        "governance": GOVERNANCE,
        "total_wall_seconds": round(time.monotonic() - overall_t0, 2),
        "transient_fort_files_removed": fort_removed,
        "phase0_baseline_host": baseline,
        "phase1_af5_s8": {
            "source": p1["source"],
            "unmodified_runner_strict_status": p1.get("unmodified_runner_strict_status", "COMPLETED_QUIET_PAIRED_DIAGNOSTIC"),
            "strict_r1_quiet_sessions_count": p1.get("strict_r1_quiet_sessions_count", 8 if p1["strict_r1_all_8_quiet_pass"] else 0),
            "ccd0_core_idle_sessions_count": p1.get("ccd0_core_idle_sessions_count", 8 if p1["ccd0_core_idle_all_8_pass"] else 0),
            "summary": p1["summary"],
        },
        "phase2_adv_r2_mass_9arm": {
            "cells_count": p2["cells_count"],
            "strict_r1_quiet_cells_count": p2["strict_r1_quiet_cells_count"],
            "ccd0_core_idle_cells_count": p2["ccd0_core_idle_cells_count"],
            "matched_error_vs_mass_fast_e1_e2": p2["matched_error_vs_mass_fast_e1_e2"],
            "cells": [
                {
                    "case_id": c["case_id"],
                    "rtol": c["rtol"],
                    "reference_status": c["reference_status"],
                    "fast_over_default_min_speedup": c["fast_over_default_min_speedup"],
                    "strict_r1_quiet_pass": c["strict_r1_quiet_pass"],
                    "ccd0_core_idle_pass": c["ccd0_core_idle_pass"],
                    "summary": c["summary"],
                }
                for c in p2["cells"]
            ],
        },
        "phase3_af3_rl_n13": {
            "wall_s": p3["wall_s"],
            "strict_r1_quiet_pass": p3["strict_r1_quiet_pass"],
            "ccd0_core_idle_pass": p3["ccd0_core_idle_pass"],
            "all_parity_ok_le_1e11": p3["all_parity_ok_le_1e11"],
            "all_meets_l0331_1_5x_vs_fast_1t": p3["all_meets_l0331_1_5x_vs_fast_1t"],
            "cases": {
                k: {kk: vv for kk, vv in v.items() if kk != "passes"}
                for k, v in p3["cases"].items()
            },
        },
        "phase4_af3_rl_n15": {
            "wall_s": p4["wall_s"],
            "strict_r1_quiet_pass": p4["strict_r1_quiet_pass"],
            "ccd0_core_idle_pass": p4["ccd0_core_idle_pass"],
            "peer_1t_vs_6t_fnv1a_match": p4["peer_1t_vs_6t_fnv1a_match"],
            "peer_1t_median_s": p4["peer_1t_median_s"],
            "peer_6t_median_s": p4["peer_6t_median_s"],
            "peer_6t_over_1t_median_speedup": p4["peer_6t_over_1t_median_speedup"],
            "peer_6t_over_1t_min_speedup": p4["peer_6t_over_1t_min_speedup"],
            "matched_error_comparison_median": p4["matched_error_comparison_median"],
            "matched_error_comparison_min": p4["matched_error_comparison_min"],
        },
        "phase5_af3_rl_n1": {
            "cells_recorded": p5["cells_recorded"],
            "q8_quotable_cells": p5["q8_quotable_cells"],
            "within_5pct_of_frozen_median_cells": p5["within_5pct_of_frozen_median_cells"],
            "strict_r1_quiet_cells": p5["strict_r1_quiet_cells"],
            "ccd0_sibling_idle_cells": p5["ccd0_sibling_idle_cells"],
            "cells": [
                {
                    "case_id": r["case_id"],
                    "rtol": r["rtol"],
                    "same_process_min_speedup_anchor_over_cand": r["same_process_min_speedup_anchor_over_cand"],
                    "anchor_drift_vs_frozen_median_pct": r["anchor_drift_vs_frozen_median_pct"],
                    "quotable_q8_inside_frozen_7rep_range": r["quotable_q8_inside_frozen_7rep_range"],
                    "within_5pct_of_frozen_median": r["within_5pct_of_frozen_median"],
                    "strict_r1_quiet_both_passes": r["strict_r1_quiet_both_passes"],
                    "ccd0_sibling_idle_both_passes": r["ccd0_sibling_idle_both_passes"],
                }
                for r in p5["cells"]
            ],
        },
        "phase6_r2_model_cost": p6,
        "status": "PASS",
    }
    write_json(OUT_DIR / "IDLE_HOST_CAMPAIGN_SUMMARY.json", summary)
    write_report_ko(summary)
    log(f"ALL 7 PHASES COMPLETE in {summary['total_wall_seconds']:.1f}s -> {OUT_DIR}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
