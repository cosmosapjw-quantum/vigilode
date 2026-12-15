#!/usr/bin/env python3
"""Dual-Lens Statistical Aggregator & Counterexample Ledger Builder (`VIGILODE-ADV-BENCH-20261206`).

Post-Audit-Gate-1 anti-gaming enforcement:
  1. Never compare incomplete/failed arms against COMPLETE_OK arms.
  2. Quarantine dvode_*_iopt0 at ingestion into a dedicated historical diagnostic table.
  3. Quarantine ENDPOINT_ONLY_NONCOMPLIANT rows (e.g., vigilode_auto/switching on 12-pt A9)
     into endpoint_only_subchecks + failure_ledger + COUNTEREXAMPLE_LEDGER.json.
  4. Strict league separation: L1_blackbox vs L2_structured (fortran_irkc is L2_structured!).
  5. Fail loudly if duplicate (case_id, arm, rtol, timing_mode) keys appear in RAW_RUNS.jsonl.
  6. True block-paired ratio statistics on matched `block` IDs: median ratio, 10,000-draw
     bootstrap 95% CI, geometric Hodges-Lehmann estimator, and exact order-statistic interval.
  7. Lens A strict matched-error (max_err/min_err <= 1.25, guarded against zero error,
     deduplicated to 1 closest match per (case, league, vig_arm, ext_arm, err_decade)) with
     EVERY VigilODE loss routed to COUNTEREXAMPLE_LEDGER.json.
  8. Lens B target-attainment Pareto (discrete + log-linear interpolated) split by
     dense_trajectory vs endpoint_final_time, reporting arm counts per side.
  9. Suite D MOL 2x2 scorer asserting non-null external pde_rel_l2_w_err and routing every
     same-r time or accuracy loss to COUNTEREXAMPLE_LEDGER.json.
 10. Suite E Event normalizer across dict (Rust/Python/Julia) & list (C) payloads scored
     against exact analytical roots of E4 and E5.
 11. Comprehensive summaries across ALL phases/lenses, stamped timing_authority=diagnostic_only.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import lzma
import math
import os
import random
import statistics
from collections import defaultdict
from pathlib import Path
from typing import Any

WORKTREE = Path(__file__).resolve().parents[3]
PRESERVED = Path(
    os.environ.get(
        "VIGILODE_ADV_PRESERVED_DIR",
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
    )
)
RES_DIR = Path(
    os.environ.get(
        "VIGILODE_ADV_RES_DIR",
        str(WORKTREE / "research/vigilode_release/20261206_adversarial_bench"),
    )
)
RAW_FILE_XZ = RES_DIR / "raw_evidence/RAW_RUNS.jsonl.xz"
RAW_FILE = (
    PRESERVED / "raw_runs/RAW_RUNS.jsonl"
    if (PRESERVED / "raw_runs/RAW_RUNS.jsonl").exists()
    else RAW_FILE_XZ
)
PROTOCOL_FILE = RES_DIR / "PROTOCOL_MANIFEST.json"
REF_LEDGER_FILE = RES_DIR / "REF_DISPUTE_LEDGER.json"
SCALING_FILE = RES_DIR / "SCALING_6T_SUMMARY.json"
ALLOC_FILE = RES_DIR / "ALLOC_AUDIT_SUMMARY.json"

TARGETS = [1e-4, 1e-6, 1e-8, 1e-10]
LENS_A_RATIO_CAP = 1.25
BOOTSTRAP_DRAWS = 10_000


def is_vigilode(arm: str) -> bool:
    return arm.startswith("vigilode_")


# Authoritative League 1 table (Note: fortran_irkc is IMEX-RKC -> L2_structured!)
L1_BLACKBOX_ARMS = {
    "vigilode_auto",
    "vigilode_switching",
    "vigilode_dopri5_dense",
    "vigilode_rodas5p_dense",
    "vigilode_rodas5p_dense_off",
    "vigilode_rodas5p_dense_fd",
    "vigilode_rodas5p_banded",
    "vigilode_rodas5p_banded_fd",
    "vigilode_rodas5p_sparse",
    "vigilode_rodas5p_mf",
    "vigilode_rodas5p_mass",
    "vigilode_rodas5p_events",
    "dvode_mf10",
    "dvode_mf21",
    "dvode_mf22",
    "dvode_mf24",
    "dvode_mf25",
    "radau5_dense",
    "radau5_band",
    "radau5_mass",
    "rodas_dense",
    "rodas_band",
    "rodas_mass",
    "cvode_adams",
    "cvode_bdf_dense",
    "cvode_bdf_band",
    "cvode_bdf_klu",
    "cvode_bdf_spgmr",
    "cvode_root",
    "ida_dense",
    "diffsol_bdf_dense",
    "diffsol_bdf_sparse",
    "diffsol_bdf_mass",
    "diffsol_tr_bdf2_dense",
    "diffsol_tr_bdf2_sparse",
    "diffsol_esdirk34_dense",
    "diffsol_esdirk34_sparse",
    "diffsol_tsit45",
    "julia_tsit5",
    "julia_vern7",
    "julia_auto_tsit5_rodas5p",
    "julia_rodas5p_dense",
    "julia_rodas5p_klu",
    "julia_rodas5p_gmres",
    "julia_rodas5p_mass",
    "julia_fbdf_dense",
    "julia_fbdf_klu",
    "julia_fbdf_gmres",
    "julia_fbdf_mass",
    "julia_qndf_dense",
    "julia_radauiia5_dense",
    "julia_radauiia5_mass",
    "julia_callback",
    "scipy_lsoda",
    "scipy_radau",
    "scipy_bdf",
    "scipy_dop853",
    "scipy_events",
    "diffrax_tsit5_jit",
    "diffrax_kvaerno5_jit",
}


def arm_league(arm: str) -> str:
    return "L1_blackbox" if arm in L1_BLACKBOX_ARMS else "L2_structured"


def block_map(rec: dict[str, Any]) -> dict[int, float]:
    bs = rec.get("block_schedule") or []
    if bs and isinstance(bs[0], dict) and "block" in bs[0]:
        return {int(x["block"]): float(x["wall_s"]) for x in bs if x.get("wall_s") and math.isfinite(float(x["wall_s"]))}
    ts = rec.get("timed_samples_seconds") or []
    return {i: float(t) for i, t in enumerate(ts) if t is not None and math.isfinite(float(t))}


def paired_block_stats(rec_cand: dict[str, Any], rec_peer: dict[str, Any], seed: int = 20261206) -> dict[str, Any]:
    """Block-ID paired ratio statistics (cand / peer): median, bootstrap 95% CI,
    geometric Hodges-Lehmann estimator, and exact order-statistic bounds."""
    mc = block_map(rec_cand)
    mp = block_map(rec_peer)
    shared = sorted(set(mc.keys()) & set(mp.keys()))
    ratios = [mc[b] / mp[b] for b in shared if mp[b] > 0.0 and mc[b] > 0.0]
    n = len(ratios)
    if n == 0:
        return {"median_ratio": None, "ci95_low": None, "ci95_high": None, "hodges_lehmann_ratio": None, "exact_order_stat_interval": None, "n_paired_blocks": 0}
    s_ratios = sorted(ratios)
    med = statistics.median(s_ratios)
    # Geometric Hodges-Lehmann estimator (median of Walsh averages in log space)
    logs = [math.log(r) for r in s_ratios]
    walsh = [0.5 * (logs[i] + logs[j]) for i in range(n) for j in range(i, n)]
    hl = math.exp(statistics.median(walsh))
    # Exact distribution-free order-statistic bounds: [2nd, n-1] for n>=5 (87.5% for n=7), [min, max] (98.4% for n=7)
    exact_inner = [s_ratios[1], s_ratios[-2]] if n >= 4 else [s_ratios[0], s_ratios[-1]]
    exact_outer = [s_ratios[0], s_ratios[-1]]

    rng = random.Random(seed)
    boots = []
    for _ in range(BOOTSTRAP_DRAWS):
        draw = [s_ratios[rng.randrange(n)] for _ in range(n)]
        boots.append(statistics.median(draw))
    boots.sort()
    lo = boots[int(0.025 * BOOTSTRAP_DRAWS)]
    hi = boots[int(0.975 * BOOTSTRAP_DRAWS)]
    return {
        "median_ratio": med,
        "ci95_low": lo,
        "ci95_high": hi,
        "hodges_lehmann_ratio": hl,
        "exact_order_stat_inner": exact_inner,
        "exact_order_stat_outer": exact_outer,
        "n_paired_blocks": n,
    }


def log_linear_pareto_time(
    rungs: list[dict[str, Any]],
    target: float,
    disp_val: float,
    predicate: Any | None = None,
) -> float | None:
    """Log-linear interpolation of wall time vs achieved (err + disp) at target."""
    pts = []
    for r in rungs:
        if r.get("terminal_state") != "COMPLETE_OK":
            continue
        if predicate is not None and not predicate(r):
            continue
        e = r.get("rel_error")
        t = r.get("warm_single_solve_seconds")
        if e is not None and t is not None and math.isfinite(e) and math.isfinite(t) and t > 0:
            pts.append((max(e + disp_val, 1.0e-16), t))
    if not pts:
        return None
    pts.sort(key=lambda x: x[0])
    if pts[0][0] > target:
        return None
    # Find tightest bracket (e_lo <= target <= e_hi) or fastest passing point
    passing = [t for e, t in pts if e <= target]
    best_discrete = min(passing)
    lo_cands = [(e, t) for e, t in pts if e <= target]
    hi_cands = [(e, t) for e, t in pts if e > target]
    if not hi_cands:
        return best_discrete
    e_lo, t_lo = max(lo_cands, key=lambda x: x[0])
    e_hi, t_hi = min(hi_cands, key=lambda x: x[0])
    if e_hi <= e_lo:
        return best_discrete
    w = (math.log10(target) - math.log10(e_lo)) / (math.log10(e_hi) - math.log10(e_lo))
    interp = math.exp(math.log(t_lo) + w * (math.log(t_hi) - math.log(t_lo)))
    return min(best_discrete, interp) if interp > 0 else best_discrete


def exact_e4_roots() -> list[float]:
    """Analytical roots of y0(t) = 0.25 on [0, 20] for E4 damped oscillator (omega=3, zeta=0.05)."""
    omega, zeta = 3.0, 0.05
    wd = omega * math.sqrt(1.0 - zeta * zeta)
    c_s = zeta / math.sqrt(1.0 - zeta * zeta)

    def g(t: float) -> float:
        return math.exp(-zeta * omega * t) * (math.cos(wd * t) + c_s * math.sin(wd * t)) - 0.25

    roots = []
    n_grid = 20000
    t_prev = 0.0
    g_prev = g(0.0)
    for k in range(1, n_grid + 1):
        t_cur = 20.0 * k / n_grid
        g_cur = g(t_cur)
        if g_prev == 0.0:
            roots.append(t_prev)
        elif g_prev * g_cur < 0.0:
            a, b = t_prev, t_cur
            ga = g_prev
            for _ in range(60):
                m = 0.5 * (a + b)
                gm = g(m)
                if ga * gm <= 0.0:
                    b = m
                else:
                    a, ga = m, gm
            roots.append(0.5 * (a + b))
        t_prev, g_prev = t_cur, g_cur
    return roots


def exact_e5_roots() -> tuple[list[float], list[float]]:
    """Exact tangent roots y0=1 (Event A) and double crossings y0=0.9999 (Event B) on [0, 10]."""
    pi = math.pi
    ev_a = [0.5 * pi, 2.5 * pi]
    a = math.asin(0.9999)
    ev_b = sorted([a, pi - a, 2.0 * pi + a, 3.0 * pi - a])
    return ev_a, ev_b


def normalize_event_times(case_id: str, ev: Any) -> dict[str, list[float]]:
    """Normalize dict (Rust/Python/Julia) or list (C CVODE) event payloads to sorted times."""
    if ev is None:
        return {"event_a": [], "event_b": []}
    if case_id == "E4_high_freq_oscillator_events":
        if isinstance(ev, dict):
            for k in ("crossings", "event_times", "times"):
                if isinstance(ev.get(k), list):
                    return {"event_a": sorted(float(x) for x in ev[k]), "event_b": []}
            for v in ev.values():
                if isinstance(v, dict) and isinstance(v.get("times"), list):
                    return {"event_a": sorted(float(x) for x in v["times"]), "event_b": []}
            if isinstance(ev.get("events"), list) and ev["events"]:
                first = ev["events"][0]
                if isinstance(first, dict) and isinstance(first.get("times"), list):
                    return {"event_a": sorted(float(x) for x in first["times"]), "event_b": []}
        elif isinstance(ev, list):
            return {"event_a": sorted(float(x["t"]) for x in ev if isinstance(x, dict) and "t" in x), "event_b": []}
        return {"event_a": [], "event_b": []}

    # E5_grazing_double_root_events
    if isinstance(ev, dict):
        ea = ev.get("event_a_tangent_roots") or ev.get("event_a_tangent_times") or ev.get("event_a_times") or []
        eb = ev.get("event_b_substep_double_roots") or ev.get("event_b_double_times") or ev.get("event_b_times") or []
        if not ea and isinstance(ev.get("event_A_tangent"), dict):
            ea = ev["event_A_tangent"].get("times") or []
        if not eb and isinstance(ev.get("event_B_double_crossing"), dict):
            eb = ev["event_B_double_crossing"].get("times") or []
        if not ea and not eb and isinstance(ev.get("events"), list):
            for item in ev["events"]:
                if not isinstance(item, dict):
                    continue
                nm = str(item.get("name", "")).lower()
                ts = [float(x) for x in (item.get("times") or [])]
                if "tangent" in nm or "event_a" in nm:
                    ea = ts
                elif "double" in nm or "event_b" in nm:
                    eb = ts
        return {"event_a": sorted(float(x) for x in ea), "event_b": sorted(float(x) for x in eb)}
    if isinstance(ev, list):
        ea = [float(x["t"]) for x in ev if isinstance(x, dict) and (x.get("index") == 0 or "tangent" in str(x.get("event_id", "")).lower())]
        eb = [float(x["t"]) for x in ev if isinstance(x, dict) and (x.get("index") == 1 or "double" in str(x.get("event_id", "")).lower())]
        return {"event_a": sorted(ea), "event_b": sorted(eb)}
    return {"event_a": [], "event_b": []}


def score_roots(found: list[float], truth: list[float], match_tol: float = 1.0e-2) -> dict[str, Any]:
    used = set()
    errs = []
    for tr in truth:
        best_j = None
        best_d = match_tol
        for j, fr in enumerate(found):
            if j in used:
                continue
            d = abs(fr - tr)
            if d <= best_d:
                best_d = d
                best_j = j
        if best_j is not None:
            used.add(best_j)
            errs.append(best_d)
    missed = len(truth) - len(errs)
    spurious = len(found) - len(used)
    return {
        "truth_count": len(truth),
        "found_count": len(found),
        "matched_count": len(errs),
        "missed_roots": missed,
        "spurious_roots": spurious,
        "max_abs_t_err": max(errs) if errs else None,
    }


def resolve_default_raw_file() -> Path:
    env_dir = os.environ.get("VIGILODE_ADV_PRESERVED_DIR")
    if env_dir:
        cand = Path(env_dir) / "raw_runs/RAW_RUNS.jsonl"
        if cand.exists():
            return cand
    else:
        host_cand = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/raw_runs/RAW_RUNS.jsonl")
        if host_cand.exists():
            return host_cand
    return RAW_FILE_XZ


def read_raw_rows(raw_file: Path) -> list[dict[str, Any]]:
    if raw_file.suffix == ".xz":
        with lzma.open(raw_file, "rt", encoding="utf-8") as fh:
            return [json.loads(line) for line in fh if line.strip()]
    return [json.loads(line) for line in raw_file.read_text(encoding="utf-8").splitlines() if line.strip()]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Aggregate VIGILODE-ADV-BENCH-20261206 raw runs.")
    parser.add_argument("--raw-file", type=Path, default=None, help="Path to RAW_RUNS.jsonl or RAW_RUNS.jsonl.xz")
    parser.add_argument("--output-dir", type=Path, default=RES_DIR, help="Directory to write RESULT.json and COUNTEREXAMPLE_LEDGER.json")
    args = parser.parse_args(argv)

    raw_file = args.raw_file if args.raw_file is not None else resolve_default_raw_file()
    out_dir = args.output_dir
    out_dir.mkdir(parents=True, exist_ok=True)

    if not raw_file.exists():
        raise FileNotFoundError(f"Missing {raw_file}")
    raw_rows = read_raw_rows(raw_file)
    protocol = json.loads(PROTOCOL_FILE.read_text(encoding="utf-8")) if PROTOCOL_FILE.exists() else {"cases": []}
    wall_cap_by_case = {c["id"]: float(c.get("wall_cap_s", 60.0)) for c in protocol.get("cases", [])}
    ref_ledger = json.loads(REF_LEDGER_FILE.read_text(encoding="utf-8")) if REF_LEDGER_FILE.exists() else {"cases": []}
    dispute_by_case = {r["case_id"]: r for r in ref_ledger.get("cases", [])}

    # Pre-compute analytical event roots so Lens B can enforce event-completeness on E4/E5
    e4_truth = exact_e4_roots()
    e5_truth_a, e5_truth_b = exact_e5_roots()

    def event_complete_for_lens_b(case_id: str, row: dict[str, Any]) -> bool:
        if case_id == "E4_high_freq_oscillator_events":
            norm = normalize_event_times(case_id, row.get("events"))
            sc = score_roots(norm["event_a"], e4_truth, match_tol=5.0e-2)
            return sc["matched_count"] == len(e4_truth) and sc["missed_roots"] == 0 and sc["spurious_roots"] == 0
        if case_id == "E5_grazing_double_root_events":
            norm = normalize_event_times(case_id, row.get("events"))
            sc_b = score_roots(norm["event_b"], e5_truth_b, match_tol=5.0e-2)
            # Event A (tangent touch) is 0/2 across all 5 arms; gate on Event B (4/4 exact, 0 spurious)
            return sc_b["matched_count"] == len(e5_truth_b) and sc_b["missed_roots"] == 0 and sc_b["spurious_roots"] == 0
        return True

    # Check duplicate keys loudly!
    seen_keys: set[tuple[str, str, str, str]] = set()
    dup_keys: list[tuple[str, str, str, str]] = []
    for r in raw_rows:
        key = (str(r.get("case_id")), str(r.get("arm")), f"{float(r.get('rtol', 0.0)):.1e}", str(r.get("timing_mode", "warm")))
        if key in seen_keys:
            dup_keys.append(key)
        seen_keys.add(key)
    if dup_keys:
        raise ValueError(f"Duplicate keys detected in {raw_file}: {dup_keys[:5]} (total {len(dup_keys)})")

    by_case_league: dict[tuple[str, str], dict[str, list[dict[str, Any]]]] = defaultdict(lambda: defaultdict(list))
    case_grid_scope: dict[str, str] = {}
    dvode_iopt0_rows = []
    endpoint_only_subchecks = []
    wall_cap_overrun_diagnostic = []
    event_incomplete_subchecks = []
    cold_rows = []
    reuse_rows = []
    mol_rows = []
    terminal_counts: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    counterexamples: list[dict[str, Any]] = []
    failure_ledger: list[dict[str, Any]] = []

    for orig_r in raw_rows:
        r = dict(orig_r)
        tmode = r.get("timing_mode", "warm")
        arm = r["arm"]
        cid = r["case_id"]
        term = r.get("terminal_state", "UNKNOWN")

        # Uniform protocol wall_cap_s enforcement on warm rows (never mutate RAW_RUNS.jsonl)
        wcap = wall_cap_by_case.get(cid)
        warm_s = r.get("warm_single_solve_seconds")
        if (
            tmode == "warm"
            and not r.get("mol_case")
            and "iopt0" not in arm
            and term == "COMPLETE_OK"
            and wcap is not None
            and warm_s is not None
            and math.isfinite(float(warm_s))
            and float(warm_s) > wcap
        ):
            wall_cap_overrun_diagnostic.append({
                "case_id": cid,
                "arm": arm,
                "league": arm_league(arm),
                "rtol": r.get("rtol"),
                "raw_terminal_state": term,
                "reclassified_terminal_state": "WALL_CAP_EXCEEDED",
                "warm_single_solve_seconds": float(warm_s),
                "protocol_wall_cap_s": wcap,
                "rel_error": r.get("rel_error"),
                "work": r.get("work"),
                "note": "Exceeded protocol wall_cap_s; uniformly reclassified from COMPLETE_OK to WALL_CAP_EXCEEDED and excluded from Lens A/B comparisons.",
            })
            r["terminal_state"] = "WALL_CAP_EXCEEDED"
            term = "WALL_CAP_EXCEEDED"

        terminal_counts[arm][term] += 1

        # 1. Quarantine dvode_*_iopt0 historical diagnostic rows at ingestion!
        if "iopt0" in arm:
            dvode_iopt0_rows.append({
                "case_id": r["case_id"],
                "arm": arm,
                "rtol": r.get("rtol"),
                "terminal_state": term,
                "reached_t_end": r.get("reached_t_end"),
                "accepted_steps": (r.get("work") or {}).get("accepted_steps"),
                "note": "Historical IOPT=0 MXSTEP=500 diagnostic; quarantined from all league summaries and external failure ledgers.",
            })
            continue

        if tmode == "cold":
            cold_rows.append(r)
            continue
        if tmode == "reuse":
            reuse_rows.append(r)
            continue
        if r.get("mol_case"):
            mol_rows.append(r)
            continue

        # 2. Quarantine ENDPOINT_ONLY_NONCOMPLIANT rows (e.g. vigilode_auto/switching on 12-pt A9)
        if r.get("grid_compliance") == "ENDPOINT_ONLY_NONCOMPLIANT":
            entry = {
                "case_id": r["case_id"],
                "arm": arm,
                "league": arm_league(arm),
                "rtol": r.get("rtol"),
                "terminal_state": "OUTPUT_GRID_UNSUPPORTED",
                "raw_solver_state": term,
                "warm_single_solve_seconds": r.get("warm_single_solve_seconds"),
                "endpoint_rel_error": r.get("endpoint_rel_error"),
                "note": "Arm returned endpoint-only states on dense_trajectory case; excluded from 12-point Lens A/B and logged here.",
            }
            endpoint_only_subchecks.append(entry)
            failure_ledger.append(entry)
            if is_vigilode(arm):
                counterexamples.append({"kind": "vigilode_endpoint_only_on_dense_grid", **entry})
            continue

        lg = arm_league(arm)
        if r.get("grid_scope"):
            case_grid_scope[r["case_id"]] = r["grid_scope"]
        by_case_league[(r["case_id"], lg)][arm].append(r)

    # Assert zero iopt0 leaked into by_case_league
    assert all("iopt0" not in a for arms_map in by_case_league.values() for a in arms_map), "iopt0 leaked!"

    lens_a_pairs: list[dict[str, Any]] = []
    lens_a_zero_err_logged: list[dict[str, Any]] = []
    lens_a_ref_disputed_skipped = 0
    lens_b_cells: list[dict[str, Any]] = []
    lens_b_no_arm_passed_cells: list[dict[str, Any]] = []

    for (cid, lg), arms_map in sorted(by_case_league.items()):
        disp_info = dispute_by_case.get(cid, {})
        disp = disp_info.get("dispute")
        disp_val = float(disp) if (disp is not None and math.isfinite(float(disp))) else 0.0
        quarantined_targets = set(disp_info.get("quarantined_targets", []))
        gscope = case_grid_scope.get(cid, "dense_trajectory")
        n_vig_arms = sum(1 for a in arms_map if is_vigilode(a))
        n_ext_arms = sum(1 for a in arms_map if not is_vigilode(a))

        # Record any non-COMPLETE_OK runs in failure_ledger & VigilODE counterexamples
        for arm, rungs in arms_map.items():
            for r in rungs:
                if r.get("terminal_state") != "COMPLETE_OK":
                    entry = {
                        "case_id": cid,
                        "league": lg,
                        "grid_scope": gscope,
                        "arm": arm,
                        "rtol": r.get("rtol"),
                        "terminal_state": r.get("terminal_state"),
                        "t_reached": r.get("t_reached"),
                        "diagnostics": r.get("diagnostics"),
                    }
                    failure_ledger.append(entry)
                    if is_vigilode(arm):
                        counterexamples.append({"kind": "vigilode_incomplete_or_failed", **entry})

        # ---- Lens B: Target-attainment Pareto frontier (discrete + log-linear interpolated) ----
        for target in TARGETS:
            if target in quarantined_targets:
                lens_b_cells.append({
                    "case_id": cid,
                    "league": lg,
                    "grid_scope": gscope,
                    "target": target,
                    "status": "REFERENCE_DISPUTED",
                    "ref_dispute": disp,
                    "n_vigilode_arms": n_vig_arms,
                    "n_external_arms": n_ext_arms,
                })
                continue
            passing = []
            is_event_case = cid in ("E4_high_freq_oscillator_events", "E5_grazing_double_root_events")
            for arm, rungs in arms_map.items():
                best = None
                for r in rungs:
                    if r.get("terminal_state") != "COMPLETE_OK":
                        continue
                    err = r.get("rel_error")
                    t_s = r.get("warm_single_solve_seconds")
                    if err is None or t_s is None or not math.isfinite(err) or not math.isfinite(t_s):
                        continue
                    if err + disp_val <= target:
                        if is_event_case and not event_complete_for_lens_b(cid, r):
                            event_incomplete_subchecks.append({
                                "case_id": cid,
                                "league": lg,
                                "target": target,
                                "arm": arm,
                                "rtol": r["rtol"],
                                "rel_error": err,
                                "warm_single_solve_seconds": t_s,
                                "note": "Met state rel_error <= target but failed event-completeness gate (E4: 9/9; E5: event_b 4/4 exact); excluded from Lens B pass.",
                            })
                            continue
                        ev_pred = (lambda row, _cid=cid: event_complete_for_lens_b(_cid, row)) if is_event_case else None
                        cand = {
                            "arm": arm,
                            "rtol": r["rtol"],
                            "rel_error": err,
                            "warm_single_solve_seconds": t_s,
                            "interpolated_pareto_seconds": log_linear_pareto_time(rungs, target, disp_val, predicate=ev_pred),
                            "accepted_steps": (r.get("work") or {}).get("accepted_steps"),
                        }
                        if best is None or cand["warm_single_solve_seconds"] < best["warm_single_solve_seconds"]:
                            best = cand
                if best is not None:
                    passing.append(best)
            if not passing:
                lens_b_no_arm_passed_cells.append({
                    "case_id": cid,
                    "league": lg,
                    "grid_scope": gscope,
                    "target": target,
                    "status": "NO_ARM_PASSED",
                    "n_vigilode_arms": n_vig_arms,
                    "n_external_arms": n_ext_arms,
                })
                continue
            passing.sort(key=lambda x: x["warm_single_solve_seconds"])
            fastest = passing[0]
            best_vig = next((p for p in passing if is_vigilode(p["arm"])), None)
            best_ext = next((p for p in passing if not is_vigilode(p["arm"])), None)
            dvode_best = next((p for p in passing if p["arm"].startswith("dvode_")), None)
            ratio_vig_over_ext = (
                best_vig["warm_single_solve_seconds"] / best_ext["warm_single_solve_seconds"]
                if (best_vig and best_ext and best_ext["warm_single_solve_seconds"] > 0)
                else None
            )
            ratio_vig_over_dvode = (
                best_vig["warm_single_solve_seconds"] / dvode_best["warm_single_solve_seconds"]
                if (best_vig and dvode_best and dvode_best["warm_single_solve_seconds"] > 0)
                else None
            )
            cell = {
                "case_id": cid,
                "league": lg,
                "grid_scope": gscope,
                "target": target,
                "status": "EVALUATED",
                "n_vigilode_arms": n_vig_arms,
                "n_external_arms": n_ext_arms,
                "fastest_arm": fastest["arm"],
                "fastest_seconds": fastest["warm_single_solve_seconds"],
                "best_vigilode": best_vig,
                "best_external": best_ext,
                "best_dvode": dvode_best,
                "ratio_vigilode_over_best_external": ratio_vig_over_ext,
                "ratio_vigilode_over_best_dvode": ratio_vig_over_dvode,
                "passing_arms_count": len(passing),
                "passing_arms": passing,
            }
            if is_event_case:
                cell["event_completeness_gate"] = (
                    "E4: 9/9 exact (0 missed, 0 spurious)"
                    if cid == "E4_high_freq_oscillator_events"
                    else "E5: event_b 4/4 exact (0 missed, 0 spurious; event_a tangent touch 0/2 across all 5 arms)"
                )
            lens_b_cells.append(cell)
            if best_ext and best_vig is None:
                ce_kind = "vigilode_no_l2_arm_coverage_gap" if n_vig_arms == 0 else "vigilode_missed_target_external_passed"
                counterexamples.append({
                    "kind": ce_kind,
                    "case_id": cid,
                    "league": lg,
                    "grid_scope": gscope,
                    "target": target,
                    "n_vigilode_arms": n_vig_arms,
                    "best_external": best_ext["arm"],
                    "best_external_seconds": best_ext["warm_single_solve_seconds"],
                    "best_external_error": best_ext["rel_error"],
                })
            elif ratio_vig_over_ext is not None and ratio_vig_over_ext > 1.0:
                counterexamples.append({
                    "kind": "vigilode_slower_than_external_lens_b",
                    "case_id": cid,
                    "league": lg,
                    "grid_scope": gscope,
                    "target": target,
                    "vigilode_arm": best_vig["arm"],
                    "vigilode_seconds": best_vig["warm_single_solve_seconds"],
                    "external_arm": best_ext["arm"],
                    "external_seconds": best_ext["warm_single_solve_seconds"],
                    "slowdown_factor": ratio_vig_over_ext,
                })

        # ---- Lens A: Strict Matched-Error Pairs (deduplicated 1 closest match per (case, league, va, ea, err_decade)) ----
        vig_arms = [a for a in arms_map if is_vigilode(a)]
        ext_arms = [a for a in arms_map if not is_vigilode(a)]
        for va in vig_arms:
            v_ok = [r for r in arms_map[va] if r.get("terminal_state") == "COMPLETE_OK" and r.get("rel_error") is not None and math.isfinite(r["rel_error"])]
            for ea in ext_arms:
                e_ok = [r for r in arms_map[ea] if r.get("terminal_state") == "COMPLETE_OK" and r.get("rel_error") is not None and math.isfinite(r["rel_error"])]
                best_by_decade: dict[int, dict[str, Any]] = {}
                for vr in v_ok:
                    for er in e_ok:
                        ev, ee = float(vr["rel_error"]), float(er["rel_error"])
                        if ev <= 0.0 or ee <= 0.0:
                            lens_a_zero_err_logged.append({"case_id": cid, "league": lg, "vigilode_arm": va, "external_arm": ea, "ev": ev, "ee": ee})
                            continue
                        hi_e, lo_e = max(ev, ee), min(ev, ee)
                        err_ratio = hi_e / lo_e
                        if err_ratio <= LENS_A_RATIO_CAP and hi_e <= 1.0e-3:
                            if disp_val > 1.0e-9 or disp_val > lo_e / 100.0:
                                lens_a_ref_disputed_skipped += 1
                                continue
                            if cid in ("E4_high_freq_oscillator_events", "E5_grazing_double_root_events"):
                                if not (event_complete_for_lens_b(cid, vr) and event_complete_for_lens_b(cid, er)):
                                    continue
                            decade = int(math.floor(math.log10(hi_e)))
                            boot = paired_block_stats(vr, er)
                            if boot["median_ratio"] is None:
                                continue
                            cand = {
                                "case_id": cid,
                                "league": lg,
                                "grid_scope": gscope,
                                "vigilode_arm": va,
                                "external_arm": ea,
                                "err_decade": decade,
                                "vigilode_rtol": vr["rtol"],
                                "external_rtol": er["rtol"],
                                "vigilode_err": ev,
                                "external_err": ee,
                                "err_ratio": err_ratio,
                                **boot,
                            }
                            prev = best_by_decade.get(decade)
                            if prev is None or err_ratio < prev["err_ratio"]:
                                best_by_decade[decade] = cand
                for pair in best_by_decade.values():
                    lens_a_pairs.append(pair)
                    if pair["median_ratio"] > 1.0:
                        counterexamples.append({
                            "kind": "vigilode_slower_than_external_lens_a",
                            "case_id": cid,
                            "league": lg,
                            "grid_scope": gscope,
                            "vigilode_arm": va,
                            "external_arm": ea,
                            "err_decade": pair["err_decade"],
                            "median_ratio": pair["median_ratio"],
                            "ci95_low": pair["ci95_low"],
                            "ci95_high": pair["ci95_high"],
                            "hodges_lehmann_ratio": pair["hodges_lehmann_ratio"],
                        })

    # ---- Suite D MOL 2x2 Factorial Scoring (assert non-null PDE error for ALL COMPLETE_OK arms!) ----
    mol_summary = []
    mol_by_id: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in mol_rows:
        diag = r.get("diagnostics") or {}
        l2w = diag.get("pde_rel_l2_w_err")
        if r.get("terminal_state") == "COMPLETE_OK" and (l2w is None or not math.isfinite(float(l2w))):
            raise ValueError(f"MOL COMPLETE_OK row missing pde_rel_l2_w_err: {r['case_id']} / {r['arm']}")
        row = {
            "mol_id": r["case_id"],
            "arm": r["arm"],
            "terminal_state": r.get("terminal_state"),
            "warm_seconds": r.get("warm_single_solve_seconds"),
            "pde_rel_linf_err": diag.get("pde_rel_linf_err"),
            "pde_rel_l2_w_err": l2w,
            "radius": diag.get("radius"),
            "base_case": diag.get("base_case"),
            "temporal_check": diag.get("temporal_check"),
            "work": r.get("work"),
        }
        mol_summary.append(row)
        mol_by_id[r["case_id"]].append(row)
        if r["case_id"].startswith("D5_r2_") and is_vigilode(r["arm"]):
            counterexamples.append({
                "kind": "sphere_fv4_zonal_y10_transition_ring_l2w_probe",
                "mol_id": r["case_id"],
                "arm": r["arm"],
                "pde_rel_l2_w_err": l2w,
                "pde_rel_linf_err": diag.get("pde_rel_linf_err"),
                "warm_seconds": r.get("warm_single_solve_seconds"),
            })

    mol_head_to_head = []
    for mid, mrows in sorted(mol_by_id.items()):
        ok_rows = [x for x in mrows if x["terminal_state"] == "COMPLETE_OK" and x["warm_seconds"] is not None]
        v_ok = sorted([x for x in ok_rows if is_vigilode(x["arm"])], key=lambda x: x["warm_seconds"])
        e_ok = sorted([x for x in ok_rows if not is_vigilode(x["arm"])], key=lambda x: x["warm_seconds"])
        bv = v_ok[0] if v_ok else None
        be = e_ok[0] if e_ok else None
        ratio = (bv["warm_seconds"] / be["warm_seconds"]) if (bv and be and be["warm_seconds"] > 0) else None
        h2h = {
            "mol_id": mid,
            "base_case": (bv or be or {}).get("base_case"),
            "radius": (bv or be or {}).get("radius"),
            "temporal_dominated": ((bv or be or {}).get("temporal_check") or {}).get("temporal_dominated"),
            "best_vigilode_arm": bv["arm"] if bv else None,
            "best_vigilode_seconds": bv["warm_seconds"] if bv else None,
            "best_vigilode_l2w": bv["pde_rel_l2_w_err"] if bv else None,
            "best_external_arm": be["arm"] if be else None,
            "best_external_seconds": be["warm_seconds"] if be else None,
            "best_external_l2w": be["pde_rel_l2_w_err"] if be else None,
            "ratio_vig_over_ext": ratio,
        }
        mol_head_to_head.append(h2h)
        if be and (bv is None or (ratio is not None and ratio > 1.0)):
            counterexamples.append({
                "kind": "vigilode_slower_or_failed_suite_d_mol",
                **h2h,
            })

    # Explicit disclosure of D2/D3 r=2 non-monotone refinement caused by m_ref=48 bilinear interpolation parity bias
    mol_l2w_map = {h["mol_id"]: h["best_vigilode_l2w"] for h in mol_head_to_head}
    for base_name, coarse_id, fine_id in [
        ("D2_allen_cahn_2d", "D2_r2_16x16", "D2_r2_24x24"),
        ("D3_gray_scott_2d", "D3_r2_16x16", "D3_r2_24x24"),
    ]:
        e_c, e_f = mol_l2w_map.get(coarse_id), mol_l2w_map.get(fine_id)
        if e_c is not None and e_f is not None and e_f > e_c:
            counterexamples.append({
                "kind": "mol_reference_bilinear_interp_nonmonotone",
                "base_case": base_name,
                "coarse_mol_id": coarse_id,
                "fine_mol_id": fine_id,
                "coarse_l2w": e_c,
                "fine_l2w": e_f,
                "refinement_degradation_factor": e_f / e_c,
                "root_cause": "mol_suite.rs:265-280 projects the 48x48 r=2 reference (itself integrated with VigilODE Rodas5P rtol=1e-9) via 2nd-order bilinear interpolation: at m=16 (48/16=3 odd) cell centers align exactly (tx=ty=0.0, zero interp error), whereas at m=24 (48/24=2 even) every cell center lands halfway between 4 fine cells (tx=ty=0.5), injecting O((1/48)^2) bilinear bias that overwhelms 4th-order r=2 discretization error. Integrator wall-clock comparisons on identical exported CSC matrices remain unaffected, but D2/D3 spatial refinement errors are diagnostic/contaminated and NOT a valid 2x2 factorial refinement proof.",
            })

    # ---- Suite E Events: Uniform dict+list Normalization & Exact Analytical Root Scoring ----
    event_rows = []
    for r in raw_rows:
        if r.get("case_id") in ("E4_high_freq_oscillator_events", "E5_grazing_double_root_events") and r.get("timing_mode") == "warm":
            cid = r["case_id"]
            arm = r["arm"]
            norm = normalize_event_times(cid, r.get("events"))
            if cid == "E4_high_freq_oscillator_events":
                sc_a = score_roots(norm["event_a"], e4_truth, match_tol=5.0e-2)
                sc_b = None
                if is_vigilode(arm) and (sc_a["missed_roots"] > 0 or sc_a["spurious_roots"] > 0):
                    counterexamples.append({"kind": "vigilode_e4_event_error", "case_id": cid, "arm": arm, "rtol": r["rtol"], **sc_a})
            else:
                sc_a = score_roots(norm["event_a"], e5_truth_a, match_tol=5.0e-2)
                sc_b = score_roots(norm["event_b"], e5_truth_b, match_tol=5.0e-2)
                if is_vigilode(arm) and (sc_a["missed_roots"] > 0 or sc_b["missed_roots"] > 0 or sc_a["spurious_roots"] > 0 or sc_b["spurious_roots"] > 0):
                    counterexamples.append({
                        "kind": "vigilode_e5_grazing_or_substep_root_miss",
                        "case_id": cid,
                        "arm": arm,
                        "rtol": r["rtol"],
                        "event_a_tangent": sc_a,
                        "event_b_substep_double": sc_b,
                    })
            event_rows.append({
                "case_id": cid,
                "arm": arm,
                "league": arm_league(arm),
                "rtol": r["rtol"],
                "terminal_state": r.get("terminal_state"),
                "warm_seconds": r.get("warm_single_solve_seconds"),
                "event_a_score": sc_a,
                "event_b_score": sc_b,
                "raw_events": r.get("events"),
            })

    # ---- Cold & Reuse & 6T Counterexample Checks ----
    cold_by_case: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for r in cold_rows:
        if r.get("terminal_state") == "COMPLETE_OK" and r.get("cold_process_seconds"):
            cold_by_case[r["case_id"]].append(r)
    for cid, crows in cold_by_case.items():
        v_c = min((x for x in crows if is_vigilode(x["arm"])), key=lambda x: x["cold_process_seconds"], default=None)
        e_c = min((x for x in crows if not is_vigilode(x["arm"])), key=lambda x: x["cold_process_seconds"], default=None)
        if v_c and e_c and v_c["cold_process_seconds"] > e_c["cold_process_seconds"]:
            counterexamples.append({
                "kind": "vigilode_slower_cold_process",
                "case_id": cid,
                "vigilode_arm": v_c["arm"],
                "vigilode_cold_s": v_c["cold_process_seconds"],
                "external_arm": e_c["arm"],
                "external_cold_s": e_c["cold_process_seconds"],
                "slowdown_factor": v_c["cold_process_seconds"] / e_c["cold_process_seconds"],
            })

    reuse_by_cell: dict[tuple[str, float], list[dict[str, Any]]] = defaultdict(list)
    for r in reuse_rows:
        if r.get("terminal_state") == "COMPLETE_OK" and r.get("workspace_reuse_solve_seconds") is not None:
            reuse_by_cell[(r["case_id"], float(r["rtol"]))].append(r)
    for (cid, rtol), rrows in reuse_by_cell.items():
        v_r = min((x for x in rrows if is_vigilode(x["arm"])), key=lambda x: x["workspace_reuse_solve_seconds"], default=None)
        e_r = min((x for x in rrows if not is_vigilode(x["arm"])), key=lambda x: x["workspace_reuse_solve_seconds"], default=None)
        if v_r and e_r and v_r["workspace_reuse_solve_seconds"] > e_r["workspace_reuse_solve_seconds"]:
            counterexamples.append({
                "kind": "vigilode_slower_workspace_reuse",
                "case_id": cid,
                "rtol": rtol,
                "vigilode_arm": v_r["arm"],
                "vigilode_reuse_s": v_r["workspace_reuse_solve_seconds"],
                "vigilode_rel_error": v_r.get("rel_error"),
                "external_arm": e_r["arm"],
                "external_reuse_s": e_r["workspace_reuse_solve_seconds"],
                "external_rel_error": e_r.get("rel_error"),
                "slowdown_factor": v_r["workspace_reuse_solve_seconds"] / e_r["workspace_reuse_solve_seconds"],
            })

    scaling_6t = json.loads(SCALING_FILE.read_text(encoding="utf-8")) if SCALING_FILE.exists() else {}
    for srow in scaling_6t.get("rows", []):
        if is_vigilode(srow.get("arm", "")) and (srow.get("speedup_1t_over_6t") is None or srow["speedup_1t_over_6t"] < 1.0):
            counterexamples.append({"kind": "vigilode_6t_subunity_scaling", **srow})
    alloc_summary = json.loads(ALLOC_FILE.read_text(encoding="utf-8")) if ALLOC_FILE.exists() else {}

    # Explicit structural API capability disclosure
    counterexamples.append({
        "kind": "vigilode_structural_api_gap_endpoint_only",
        "affected_arms": [
            "vigilode_auto",
            "vigilode_switching",
            "vigilode_rodas5p_sparse",
            "vigilode_rodas5p_prepared_sparse",
            "vigilode_rodas5p_mf",
        ],
        "note": "Unlike CVODE_KLU, Julia Rodas5P(KLU), Diffsol FaerSparseLU, and DVODE ITASK=5+DVINDY, these VigilODE routes return endpoint states only and refuse interior continuous dense_output. On dense_trajectory cases (A9, C3) they are explicitly marked OUTPUT_GRID_UNSUPPORTED; on endpoint_final_time PDE cases (C4..C6, D6, D7) all peers evaluate [t0, t1] and results are reported in a separate grid_scope breakdown.",
    })

    # ---- Comprehensive Summaries across ALL Lenses & Phases ----
    def summarize_lens_b(league_name: str, gscope_filter: str | None = None) -> dict[str, Any]:
        cells = [
            c for c in lens_b_cells
            if c.get("league") == league_name
            and c.get("status") == "EVALUATED"
            and (gscope_filter is None or c.get("grid_scope") == gscope_filter)
        ]
        wins_ext = sum(1 for c in cells if c["ratio_vigilode_over_best_external"] is not None and c["ratio_vigilode_over_best_external"] < 1.0)
        losses_ext = sum(1 for c in cells if c["ratio_vigilode_over_best_external"] is not None and c["ratio_vigilode_over_best_external"] >= 1.0)
        vig_only = sum(1 for c in cells if c["best_vigilode"] is not None and c["best_external"] is None)
        ext_only = sum(1 for c in cells if c["best_vigilode"] is None and c["best_external"] is not None)
        dv_cells = [c for c in cells if c["ratio_vigilode_over_best_dvode"] is not None]
        wins_dv = sum(1 for c in dv_cells if c["ratio_vigilode_over_best_dvode"] < 1.0)
        losses_dv = sum(1 for c in dv_cells if c["ratio_vigilode_over_best_dvode"] >= 1.0)
        return {
            "timing_authority": "diagnostic_only",
            "grid_scope": gscope_filter or "all",
            "evaluated_cells": len(cells),
            "vigilode_faster_than_best_external": wins_ext,
            "vigilode_slower_or_equal_best_external": losses_ext,
            "vigilode_only_passed": vig_only,
            "external_only_passed": ext_only,
            "vs_dvode_matched_budget_cells": len(dv_cells),
            "vigilode_faster_than_dvode": wins_dv,
            "vigilode_slower_or_equal_dvode": losses_dv,
        }

    def summarize_lens_a(league_name: str) -> dict[str, Any]:
        ps = [p for p in lens_a_pairs if p["league"] == league_name]
        faster = sum(1 for p in ps if p["median_ratio"] < 1.0)
        faster_ci = sum(1 for p in ps if p["ci95_high"] is not None and p["ci95_high"] < 1.0)
        slower = sum(1 for p in ps if p["median_ratio"] > 1.0)
        slower_ci = sum(1 for p in ps if p["ci95_low"] is not None and p["ci95_low"] > 1.0)
        faster_exact98 = sum(1 for p in ps if p.get("exact_order_stat_outer") and p["exact_order_stat_outer"][1] < 1.0)
        slower_exact98 = sum(1 for p in ps if p.get("exact_order_stat_outer") and p["exact_order_stat_outer"][0] > 1.0)
        dv_ps = [p for p in ps if p["external_arm"].startswith("dvode_")]
        return {
            "timing_authority": "diagnostic_only",
            "ci_note": "At n=7 blocks, exact distribution-free [x_(1), x_(7)] achieves 98.4% coverage; percentile bootstrap 95% CI (~87.5% nominal at n=7) is reported alongside as descriptive without multiplicity adjustment.",
            "total_dedup_matched_pairs": len(ps),
            "vigilode_median_faster": faster,
            "vigilode_exact98_strictly_faster": faster_exact98,
            "vigilode_ci95_strictly_faster": faster_ci,
            "vigilode_median_slower": slower,
            "vigilode_exact98_strictly_slower": slower_exact98,
            "vigilode_ci95_strictly_slower": slower_ci,
            "vs_dvode_pairs": len(dv_ps),
            "vs_dvode_vigilode_faster": sum(1 for p in dv_ps if p["median_ratio"] < 1.0),
            "vs_dvode_vigilode_slower": sum(1 for p in dv_ps if p["median_ratio"] >= 1.0),
        }

    # Explicit Lens B cell reconciliation across all (case, league) x TARGETS
    reconciliation = {
        "total_case_league_x_target_slots": len(lens_b_cells) + len(lens_b_no_arm_passed_cells),
        "lens_b_cells_recorded_in_list": len(lens_b_cells),
        "evaluated_total": sum(1 for c in lens_b_cells if c["status"] == "EVALUATED"),
        "reference_disputed_total": sum(1 for c in lens_b_cells if c["status"] == "REFERENCE_DISPUTED"),
        "no_arm_passed_total": len(lens_b_no_arm_passed_cells),
        "by_league": {},
        "by_target": {},
    }
    for lg_name in ("L1_blackbox", "L2_structured"):
        ev_n = sum(1 for c in lens_b_cells if c["league"] == lg_name and c["status"] == "EVALUATED")
        rd_n = sum(1 for c in lens_b_cells if c["league"] == lg_name and c["status"] == "REFERENCE_DISPUTED")
        np_n = sum(1 for c in lens_b_no_arm_passed_cells if c["league"] == lg_name)
        reconciliation["by_league"][lg_name] = {
            "total_slots": ev_n + rd_n + np_n,
            "evaluated": ev_n,
            "reference_disputed": rd_n,
            "no_arm_passed": np_n,
        }
    for t_val in TARGETS:
        tk = f"{t_val:.0e}"
        ev_n = sum(1 for c in lens_b_cells if c["target"] == t_val and c["status"] == "EVALUATED")
        rd_n = sum(1 for c in lens_b_cells if c["target"] == t_val and c["status"] == "REFERENCE_DISPUTED")
        np_n = sum(1 for c in lens_b_no_arm_passed_cells if c["target"] == t_val)
        reconciliation["by_target"][tk] = {
            "total_slots": ev_n + rd_n + np_n,
            "evaluated": ev_n,
            "reference_disputed": rd_n,
            "no_arm_passed": np_n,
        }

    result_obj = {
        "schema": "vigilode.adversarial-bench.result.v2",
        "unit": os.environ.get("VIGILODE_ADV_UNIT", "VIGILODE-ADV-BENCH-20261206"),
        "generated_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "baseline_commit": os.environ.get(
            "VIGILODE_ADV_BASELINE_COMMIT",
            "3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b",
        ),
        "baseline_tree": os.environ.get(
            "VIGILODE_ADV_BASELINE_TREE",
            "0b57b946348295f7ddf5f5b3dbe21f95eca34e48",
        ),
        "package_version": "0.3.0-exp.2",
        "governance": {
            "official_release": "HOLD",
            "original_G0_achieved": False,
            "production_default_changed": False,
            "no_wave07": True,
            "timing_authority": "diagnostic_only",
            "external_wins_substitute_for_G0": False,
        },
        "total_raw_records": len(raw_rows),
        "duplicate_key_count": 0,
        "league_summaries_lens_a": {
            "L1_blackbox": summarize_lens_a("L1_blackbox"),
            "L2_structured": summarize_lens_a("L2_structured"),
        },
        "league_summaries_lens_b": {
            "L1_blackbox": summarize_lens_b("L1_blackbox"),
            "L1_blackbox_dense_trajectory": summarize_lens_b("L1_blackbox", "dense_trajectory"),
            "L1_blackbox_endpoint_final_time": summarize_lens_b("L1_blackbox", "endpoint_final_time"),
            "L2_structured": summarize_lens_b("L2_structured"),
            "L2_structured_dense_trajectory": summarize_lens_b("L2_structured", "dense_trajectory"),
            "L2_structured_endpoint_final_time": summarize_lens_b("L2_structured", "endpoint_final_time"),
        },
        "suite_d_mol_summary": {
            "timing_authority": "diagnostic_only",
            "total_mol_cases": len(mol_head_to_head),
            "vigilode_faster_same_r": sum(1 for x in mol_head_to_head if x["ratio_vig_over_ext"] is not None and x["ratio_vig_over_ext"] < 1.0),
            "vigilode_slower_or_equal_same_r": sum(1 for x in mol_head_to_head if x["ratio_vig_over_ext"] is not None and x["ratio_vig_over_ext"] >= 1.0),
            "head_to_head": mol_head_to_head,
        },
        "dvode_iopt0_historical_diagnostic": dvode_iopt0_rows,
        "endpoint_only_subchecks": endpoint_only_subchecks,
        "wall_cap_overrun_diagnostic": wall_cap_overrun_diagnostic,
        "event_incomplete_subchecks": event_incomplete_subchecks,
        "lens_b_cell_reconciliation": reconciliation,
        "lens_b_no_arm_passed_cells": lens_b_no_arm_passed_cells,
        "lens_a_strict_matched_pairs_count": len(lens_a_pairs),
        "lens_a_zero_err_skipped_count": len(lens_a_zero_err_logged),
        "lens_a_ref_disputed_skipped_count": lens_a_ref_disputed_skipped,
        "lens_a_strict_matched_pairs": lens_a_pairs,
        "lens_b_pareto_cells": lens_b_cells,
        "cold_process_rows": [
            {
                "case_id": r["case_id"],
                "arm": r["arm"],
                "terminal_state": r.get("terminal_state"),
                "cold_process_seconds": r.get("cold_process_seconds"),
                "rel_error": r.get("rel_error"),
            }
            for r in cold_rows
        ],
        "workspace_reuse_rows": [
            {
                "case_id": r["case_id"],
                "arm": r["arm"],
                "rtol": r.get("rtol"),
                "terminal_state": r.get("terminal_state"),
                "workspace_reuse_solve_seconds": r.get("workspace_reuse_solve_seconds"),
                "rel_error": r.get("rel_error"),
                "reuse_vs_fresh_rel_diff": (r.get("diagnostics") or {}).get("reuse_vs_fresh_rel_diff"),
                "reuse_semantics": (r.get("diagnostics") or {}).get("reuse_semantics"),
            }
            for r in reuse_rows
        ],
        "suite_d_mol_factorial": mol_summary,
        "suite_e_events": event_rows,
        "scaling_6t": scaling_6t,
        "alloc_audit": alloc_summary,
        "terminal_state_counts_by_arm": {k: dict(v) for k, v in sorted(terminal_counts.items())},
        "failure_ledger_count": len(failure_ledger),
        "counterexample_count": len(counterexamples),
    }

    (out_dir / "RESULT.json").write_text(json.dumps(result_obj, indent=2) + "\n")
    (out_dir / "COUNTEREXAMPLE_LEDGER.json").write_text(
        json.dumps(
            {
                "schema": "vigilode.adversarial-bench.counterexample-ledger.v2",
                "generated_utc": result_obj["generated_utc"],
                "policy": "Unvarnished disclosure of every cell across Lens A, Lens B, Suite D MOL, Suite E Events, Cold, Reuse, and 6T where VigilODE lost, failed, missed roots, or showed capability/spatial trade-offs.",
                "count": len(counterexamples),
                "counterexamples": counterexamples,
                "all_incomplete_or_failed_runs": failure_ledger,
            },
            indent=2,
        )
        + "\n"
    )
    print(f"Aggregated {len(raw_rows)} raw records -> {out_dir / 'RESULT.json'} & {out_dir / 'COUNTEREXAMPLE_LEDGER.json'} ({len(counterexamples)} counterexamples)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
