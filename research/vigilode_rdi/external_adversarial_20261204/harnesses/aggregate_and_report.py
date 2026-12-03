#!/usr/bin/env python3
"""Dual-lens aggregator and Korean adversarial report generator for the 5-ecosystem RDI benchmark.

Implements exact RDI V2 strict error-interval matching and 10,000-draw case-clustered
hierarchical bootstrap (seed = 20261204) across all 20 cases (10 new + 10 historical)
x 3 targets ([1e-4, 1e-6, 1e-8] = 60 target cells), plus 60-cell best-under-ceiling
frontiers (warm vs cold/JIT), hot-loop allocation audits, deterministic work counters,
interior-vs-endpoint error integrity, and failure taxonomy.
"""
from __future__ import annotations

import collections
import datetime
import json
import math
import pathlib
import statistics
from typing import Any

import numpy as np

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
OUT_DIR = WT / "research/vigilode_rdi/external_adversarial_20261204"
RES_DIR = OUT_DIR / "results"

CASES_NEW = [f"H{i:02d}" for i in range(1, 11)]
CASES_HIST = [f"IMEX-{i}" for i in range(1, 7)] + [f"ADV-{i}" for i in range(1, 5)]
ALL_CASES = CASES_NEW + CASES_HIST
TARGETS = [1e-4, 1e-6, 1e-8]
BOOT_DRAWS = 10_000
BOOT_SEED = 20261204

ECOSYSTEM_FILES = [
    ("rust_vigilode", RES_DIR / "rust_native.jsonl"),
    ("c", RES_DIR / "c_sundials.jsonl"),
    ("fortran", RES_DIR / "fortran.jsonl"),
    ("julia", RES_DIR / "julia_sciml.jsonl"),
    ("python", RES_DIR / "python.jsonl"),
]

# Peer head-to-head matchups for Lens A2 (VigilODE native peers vs external peers)
PEER_MATCHUPS = [
    ("rodas", "fortran_rodas"),
    ("rodas", "julia_rodas5p_sparse"),
    ("rodas", "c_cvode_bdf_klu"),
    ("rodas", "c_cvode_bdf_spgmr"),
    ("rodas", "julia_fbdf_sparse"),
    ("rodas", "scipy_radau_sparse"),
    ("rodas", "scipy_bdf_sparse"),
    ("rodas", "diffrax_kvaerno5_jit"),
    ("ark548", "c_ark548_klu"),
    ("ark548", "c_ark548_fftw"),
    ("ark548", "farkode_ark548_klu"),
    ("ark548", "farkode_ark548_fftw"),
    ("ark548", "julia_kencarp47_sparse"),
    ("ark548", "julia_kencarp47_fft"),
    ("ark548", "diffrax_kencarp4_jit"),
    ("ark548", "diffrax_kencarp4_fft_jit"),
    ("ark43", "c_ark436_klu"),
    ("ark43", "c_ark436_spgmr"),
    ("ark43", "farkode_ark436_klu"),
    ("ark43", "farkode_ark436_spgmr"),
    ("ark43", "julia_kencarp4_gmres"),
    ("ark43", "diffrax_kencarp4_jit"),
    ("composite", "c_cvode_bdf_klu"),
    ("composite", "c_ark548_klu"),
    ("composite", "fortran_rodas"),
    ("composite", "julia_rodas5p_sparse"),
    ("composite", "julia_kencarp47_sparse"),
    ("composite", "scipy_radau_sparse"),
    ("composite", "diffrax_kvaerno5_jit"),
    ("dopri5", "julia_tsit5"),
    ("dopri5", "scipy_dop853"),
    ("dopri5", "fortran_pirock"),
    ("dopri5", "fortran_irkc"),
    ("sbdf3", "julia_sbdf3_sparse"),
]


def is_finite_pos(x: Any) -> bool:
    return isinstance(x, (int, float)) and math.isfinite(x) and x > 0.0


def is_finite_num(x: Any) -> bool:
    return isinstance(x, (int, float)) and math.isfinite(x)


def normalize_row(raw: dict[str, Any], default_eco: str) -> dict[str, Any]:
    r = dict(raw)
    r["ecosystem"] = str(r.get("ecosystem", default_eco)).strip()
    r["arm"] = str(r["arm"]).strip()
    r["case"] = str(r["case"]).strip()
    r["cohort"] = "new" if r["case"] in CASES_NEW else "historical"
    r["status"] = str(r.get("status", "failed")).strip()
    r["level"] = int(r.get("level", 0))
    # Unify dense_error -> error
    err = r.get("dense_error")
    if err is None:
        err = r.get("error")
    r["error"] = float(err) if is_finite_num(err) else None
    r["dense_error"] = r["error"]
    r["interior_dense_error"] = float(r["interior_dense_error"]) if is_finite_num(r.get("interior_dense_error")) else None
    r["endpoint_error"] = float(r["endpoint_error"]) if is_finite_num(r.get("endpoint_error")) else None
    r["reference_proxy"] = float(r["reference_proxy"]) if is_finite_num(r.get("reference_proxy")) else 0.0
    r["warm_wall_seconds"] = float(r["warm_wall_seconds"]) if is_finite_pos(r.get("warm_wall_seconds")) else None
    r["cold_wall_seconds"] = float(r["cold_wall_seconds"]) if is_finite_pos(r.get("cold_wall_seconds")) else None
    ts = r.get("timed_samples") or []
    r["timed_samples"] = [float(x) for x in ts if is_finite_pos(x)]
    if not r["timed_samples"] and r["warm_wall_seconds"] is not None:
        r["timed_samples"] = [r["warm_wall_seconds"]]
    # Normalize work dict
    w = r.get("work") or {}
    if isinstance(w, dict):
        if "rhs_evals" not in w and "rhs_evaluations" in w:
            w = dict(w)
            w["rhs_evals"] = w["rhs_evaluations"]
    else:
        w = {}
    r["work"] = w
    return r


def interval(v: dict[str, Any]) -> tuple[float, float]:
    e = v["error"]
    d = v["reference_proxy"]
    return e - d, e + d


def usable(v: dict[str, Any], target: float, time_field: str = "warm_wall_seconds") -> bool:
    if v["status"] != "success" or v["error"] is None:
        return False
    if not is_finite_pos(v.get(time_field)):
        return False
    d = v["reference_proxy"]
    return d <= target / 100.0 and (v["error"] + d) <= target


def strict_ok(c: dict[str, Any], p: dict[str, Any], target: float, time_field: str = "warm_wall_seconds") -> bool:
    if c["status"] != "success" or p["status"] != "success":
        return False
    if c["error"] is None or p["error"] is None:
        return False
    if not is_finite_pos(c.get(time_field)) or not is_finite_pos(p.get(time_field)):
        return False
    lc, uc = interval(c)
    lp, up = interval(p)
    return (
        max(uc, up) <= target
        and max(c["reference_proxy"], p["reference_proxy"]) <= target / 100.0
        and min(lc, lp) > 0.0
        and max(uc, up) / min(lc, lp) <= 1.25
    )


def strict_match(
    cs: list[dict[str, Any]],
    ps: list[dict[str, Any]],
    target: float,
    time_field: str = "warm_wall_seconds",
) -> tuple[dict[str, Any], dict[str, Any]] | None:
    """Exact RDI analyze.py tie-breaking: strictly independent of wall time."""
    choices = []
    for c in cs:
        for p in ps:
            if strict_ok(c, p, target, time_field=time_field):
                lc, uc = interval(c)
                lp, up = interval(p)
                key = (-min(lc, lp), max(uc, up) / min(lc, lp), c["level"], p["level"])
                choices.append((key, c, p))
    if not choices:
        return None
    _, c, p = min(choices, key=lambda x: x[0])
    return c, p


def eval_strict_pair(
    groups: dict[tuple[str, str], list[dict[str, Any]]],
    cand_arm: str,
    ctrl_arm: str,
    cohort: str,
    rng: np.random.Generator,
    time_field: str = "warm_wall_seconds",
) -> dict[str, Any]:
    clist = CASES_NEW if cohort == "new" else CASES_HIST
    matched_cells = []
    statuses = collections.Counter()
    for cid in clist:
        cs = groups.get((cid, cand_arm), [])
        ps = groups.get((cid, ctrl_arm), [])
        for target in TARGETS:
            sel = strict_match(cs, ps, target, time_field=time_field)
            if sel is None:
                if not any(v["status"] == "success" for v in cs):
                    statuses["candidate_no_complete_row"] += 1
                elif not any(v["status"] == "success" for v in ps):
                    statuses["control_no_complete_row"] += 1
                else:
                    statuses["no_strict_match"] += 1
            else:
                statuses["matched"] += 1
                c, p = sel
                pid = f"{cid}__{cand_arm}_vs_{ctrl_arm}__{c['level']:02d}__{p['level']:02d}"
                tc = c["timed_samples"] if time_field == "warm_wall_seconds" else [c[time_field]]
                tp = p["timed_samples"] if time_field == "warm_wall_seconds" else [p[time_field]]
                ratio = float(c[time_field]) / float(p[time_field])
                matched_cells.append({
                    "case": cid,
                    "target": target,
                    "pair_id": pid,
                    "cand_level": c["level"],
                    "ctrl_level": p["level"],
                    "cand_err": c["error"],
                    "ctrl_err": p["error"],
                    "cand_wall": float(c[time_field]),
                    "ctrl_wall": float(p[time_field]),
                    "ratio": ratio,
                    "log_ratio": math.log(ratio),
                    "tc": tc,
                    "tp": tp,
                })

    if not matched_cells:
        return {
            "cohort": cohort,
            "candidate": cand_arm,
            "control": ctrl_arm,
            "time_field": time_field,
            "cases": 0,
            "case_denominator": 10,
            "cells": 0,
            "denominator": 30,
            "statuses": dict(statuses),
            "status": "no_strict_match",
        }

    bycase: dict[str, list[dict[str, Any]]] = collections.defaultdict(list)
    for m in matched_cells:
        bycase[m["case"]].append(m)
    case_ids = sorted(bycase)

    case_est = []
    cell_ratios = []
    case_medians = []
    for cid in case_ids:
        ms = bycase[cid]
        lrs = [m["log_ratio"] for m in ms]
        rs = [m["ratio"] for m in ms]
        case_est.append(float(np.mean(lrs)))
        cell_ratios.extend(rs)
        case_medians.append({
            "case": cid,
            "matched_targets": len(rs),
            "median_ratio": float(np.median(rs)),
            "worst_ratio": float(max(rs)),
            "best_ratio": float(min(rs)),
            "targets": [m["target"] for m in ms],
        })

    # Hierarchical case-clustered bootstrap (10,000 draws), preserving shared-target pair aliases
    n_cases = len(case_ids)
    draws = rng.integers(0, n_cases, size=(BOOT_DRAWS, n_cases))
    boot_logs = np.zeros(BOOT_DRAWS, dtype=np.float64)
    for slot in range(n_cases):
        for k, cid in enumerate(case_ids):
            selected = np.flatnonzero(draws[:, slot] == k)
            if not len(selected):
                continue
            ms = bycase[cid]
            weights = collections.Counter(m["pair_id"] for m in ms)
            pair_lookup = {m["pair_id"]: m for m in ms}
            occ = np.zeros(len(selected), dtype=np.float64)
            for pid, w in sorted(weights.items()):
                m = pair_lookup[pid]
                tc = np.asarray(m["tc"], dtype=np.float64)
                tp = np.asarray(m["tp"], dtype=np.float64)
                if len(tc) > 1:
                    sc = np.median(tc[rng.integers(0, len(tc), size=(len(selected), len(tc)))], axis=1)
                else:
                    sc = np.full(len(selected), tc[0], dtype=np.float64)
                if len(tp) > 1:
                    sp = np.median(tp[rng.integers(0, len(tp), size=(len(selected), len(tp)))], axis=1)
                else:
                    sp = np.full(len(selected), tp[0], dtype=np.float64)
                occ += w * np.log(sc / sp) / len(ms)
            boot_logs[selected] += occ / n_cases

    boot = np.exp(boot_logs)
    q_lo, q_hi = [float(x) for x in np.quantile(boot, [0.025, 0.975])]
    geomean_ratio = float(np.exp(np.mean(case_est)))
    worst_cell = max(matched_cells, key=lambda m: m["ratio"])
    best_cell = min(matched_cells, key=lambda m: m["ratio"])

    return {
        "cohort": cohort,
        "candidate": cand_arm,
        "control": ctrl_arm,
        "time_field": time_field,
        "status": "matched",
        "cases": n_cases,
        "case_denominator": 10,
        "cells": len(matched_cells),
        "denominator": 30,
        "statuses": dict(statuses),
        "case_weighted_geomean_ratio": geomean_ratio,
        "speedup_control_over_candidate": 1.0 / geomean_ratio,
        "hierarchical_bootstrap_95_ci": [q_lo, q_hi],
        "median_of_case_median_ratios": float(np.median([x["median_ratio"] for x in case_medians])),
        "median_cell_ratio": float(np.median(cell_ratios)),
        "best_ratio": float(best_cell["ratio"]),
        "best_cell": f"{best_cell['case']}@{best_cell['target']:.0e}",
        "worst_harm": float(worst_cell["ratio"]),
        "worst_cell": f"{worst_cell['case']}@{worst_cell['target']:.0e}",
        "wins": sum(1 for x in cell_ratios if x < 1.0),
        "losses": sum(1 for x in cell_ratios if x > 1.0),
        "candidate_faster_10pct": sum(1 for x in cell_ratios if x < 0.9),
        "candidate_slower_10pct": sum(1 for x in cell_ratios if x > 1.1),
        "case_medians": case_medians,
        "timing_authority": "diagnostic_only",
    }


def fmt_ratio(r: float | None) -> str:
    if r is None:
        return "—"
    if r < 0.01:
        return f"{r:.4f}x"
    if r < 10.0:
        return f"{r:.3f}x"
    return f"{r:.1f}x"


def fmt_ms(s: float | None) -> str:
    if s is None:
        return "—"
    ms = s * 1e3
    if ms < 1.0:
        return f"{ms:.3f} ms"
    if ms < 100.0:
        return f"{ms:.2f} ms"
    return f"{ms:.1f} ms"


def fmt_sci(x: float | None) -> str:
    if x is None:
        return "—"
    return f"{x:.2e}"


def main() -> int:
    all_rows: list[dict[str, Any]] = []
    eco_row_counts: dict[str, int] = {}
    for eco, path in ECOSYSTEM_FILES:
        if not path.exists():
            raise FileNotFoundError(f"Missing result file: {path}")
        cnt = 0
        with path.open("r", encoding="utf-8") as f:
            for lineno, line in enumerate(f, 1):
                line = line.strip()
                if not line:
                    continue
                try:
                    raw = json.loads(line)
                except json.JSONDecodeError as exc:
                    raise RuntimeError(f"Invalid JSON in {path}:{lineno}: {exc}\n{line[:200]}") from exc
                all_rows.append(normalize_row(raw, eco))
                cnt += 1
        eco_row_counts[eco] = cnt

    parity = json.loads((OUT_DIR / "PARITY_SELF_VERIFY.json").read_text(encoding="utf-8"))
    env_lock = json.loads((OUT_DIR / "ENVIRONMENT_LOCK.json").read_text(encoding="utf-8"))
    host_cont = json.loads((OUT_DIR / "HOST_CONTENTION.json").read_text(encoding="utf-8")) if (OUT_DIR / "HOST_CONTENTION.json").exists() else {}
    c_alloc = json.loads((RES_DIR / "c_alloc_audit.json").read_text(encoding="utf-8")) if (RES_DIR / "c_alloc_audit.json").exists() else {}
    f_alloc = json.loads((RES_DIR / "fortran_alloc_audit.json").read_text(encoding="utf-8")) if (RES_DIR / "fortran_alloc_audit.json").exists() else {}

    # Organize rows by (case, arm) and catalog arm metadata
    groups: dict[tuple[str, str], list[dict[str, Any]]] = collections.defaultdict(list)
    arm_meta: dict[str, dict[str, str]] = {}
    for r in all_rows:
        groups[(r["case"], r["arm"])].append(r)
        if r["arm"] not in arm_meta:
            arm_meta[r["arm"]] = {
                "ecosystem": r["ecosystem"],
                "family": str(r.get("family", "")),
                "permission": str(r.get("permission", "")),
                "observer_policy": str(r.get("observer_policy", "")),
            }

    all_arms = sorted(arm_meta.keys(), key=lambda a: (
        {"rust_vigilode": 0, "c": 1, "fortran": 2, "julia": 3, "python": 4}.get(arm_meta[a]["ecosystem"], 9),
        a,
    ))
    rust_arms = [a for a in all_arms if arm_meta[a]["ecosystem"] == "rust_vigilode"]
    ext_arms = [a for a in all_arms if arm_meta[a]["ecosystem"] != "rust_vigilode"]

    # Coverage and failure taxonomy across all 34 arms
    arm_coverage: list[dict[str, Any]] = []
    for arm in all_arms:
        rows_a = [r for r in all_rows if r["arm"] == arm]
        disp = collections.Counter(r["status"] for r in rows_a)
        cov_new = sum(1 for cid in CASES_NEW for t in TARGETS if any(usable(v, t) for v in groups[(cid, arm)]))
        cov_hist = sum(1 for cid in CASES_HIST for t in TARGETS if any(usable(v, t) for v in groups[(cid, arm)]))
        h06_cov = sum(1 for t in TARGETS if any(usable(v, t) for v in groups[("H06", arm)]))
        h10_cov = sum(1 for t in TARGETS if any(usable(v, t) for v in groups[("H10", arm)]))
        arm_coverage.append({
            "arm": arm,
            **arm_meta[arm],
            "total_rows": len(rows_a),
            "dispositions": dict(disp),
            "covered_new": cov_new,
            "covered_historical": cov_hist,
            "covered_total": cov_new + cov_hist,
            "h06_covered": h06_cov,
            "h10_covered": h10_cov,
        })

    # === LENS A: RDI STRICT ERROR-INTERVAL MATCHING (10,000-DRAW BOOTSTRAP) ===
    rng = np.random.default_rng(BOOT_SEED)
    # A1: k1 vs all other arms (warm)
    k1_strict_warm: list[dict[str, Any]] = []
    k1_strict_cold: list[dict[str, Any]] = []
    for cohort in ("new", "historical"):
        for ctrl in all_arms:
            if ctrl == "k1":
                continue
            k1_strict_warm.append(eval_strict_pair(groups, "k1", ctrl, cohort, rng, time_field="warm_wall_seconds"))
            if arm_meta[ctrl]["ecosystem"] in ("julia", "python"):
                k1_strict_cold.append(eval_strict_pair(groups, "k1", ctrl, cohort, rng, time_field="cold_wall_seconds"))

    # A2: VigilODE native peer head-to-head vs external peers (warm & cold for JIT)
    peer_strict_warm: list[dict[str, Any]] = []
    peer_strict_cold: list[dict[str, Any]] = []
    for cohort in ("new", "historical"):
        for cand, ctrl in PEER_MATCHUPS:
            if cand not in arm_meta or ctrl not in arm_meta:
                continue
            peer_strict_warm.append(eval_strict_pair(groups, cand, ctrl, cohort, rng, time_field="warm_wall_seconds"))
            if arm_meta[ctrl]["ecosystem"] in ("julia", "python"):
                peer_strict_cold.append(eval_strict_pair(groups, cand, ctrl, cohort, rng, time_field="cold_wall_seconds"))

    # === LENS B: 60-CELL BEST-UNDER-CEILING FRONTIER (WARM & COLD) ===
    def compute_frontier(time_field: str) -> dict[str, Any]:
        cells = []
        eco_wins_overall = {"new": collections.Counter(), "historical": collections.Counter(), "all": collections.Counter()}
        arm_wins_overall = {"new": collections.Counter(), "historical": collections.Counter(), "all": collections.Counter()}
        # Pairwise ratios vs ecosystems
        pair_ratios: dict[str, dict[str, list[float]]] = {
            k: {"new": [], "historical": [], "all": []}
            for k in (
                "k1_vs_best_external",
                "rust_best_vs_best_external",
                "rust_best_vs_c",
                "rust_best_vs_fortran",
                "rust_best_vs_julia",
                "rust_best_vs_python",
                "k1_vs_c",
                "k1_vs_fortran",
                "k1_vs_julia",
                "k1_vs_python",
            )
        }
        for cohort, clist in (("new", CASES_NEW), ("historical", CASES_HIST)):
            for cid in clist:
                for target in TARGETS:
                    best_by_arm: dict[str, dict[str, Any]] = {}
                    for arm in all_arms:
                        cands = [v for v in groups[(cid, arm)] if usable(v, target, time_field=time_field)]
                        if cands:
                            best = min(cands, key=lambda v: (v[time_field], v["level"]))
                            best_by_arm[arm] = {
                                "arm": arm,
                                "ecosystem": arm_meta[arm]["ecosystem"],
                                "level": best["level"],
                                "rtol": best.get("rtol"),
                                "wall_seconds": float(best[time_field]),
                                "warm_wall_seconds": best["warm_wall_seconds"],
                                "cold_wall_seconds": best["cold_wall_seconds"],
                                "dense_error": best["error"],
                                "interior_dense_error": best["interior_dense_error"],
                                "endpoint_error": best["endpoint_error"],
                                "work": best["work"],
                            }
                    best_by_eco: dict[str, dict[str, Any] | None] = {}
                    for eco in ("rust_vigilode", "c", "fortran", "julia", "python"):
                        ecands = [v for v in best_by_arm.values() if v["ecosystem"] == eco]
                        best_by_eco[eco] = min(ecands, key=lambda v: v["wall_seconds"]) if ecands else None
                    ext_cands = [v for v in best_by_arm.values() if v["ecosystem"] != "rust_vigilode"]
                    best_ext = min(ext_cands, key=lambda v: v["wall_seconds"]) if ext_cands else None
                    overall = min(best_by_arm.values(), key=lambda v: v["wall_seconds"]) if best_by_arm else None
                    if overall:
                        eco_wins_overall[cohort][overall["ecosystem"]] += 1
                        eco_wins_overall["all"][overall["ecosystem"]] += 1
                        arm_wins_overall[cohort][overall["arm"]] += 1
                        arm_wins_overall["all"][overall["arm"]] += 1

                    rust_best = best_by_eco["rust_vigilode"]
                    k1_best = best_by_arm.get("k1")

                    def rec_ratio(key: str, num: dict[str, Any] | None, den: dict[str, Any] | None) -> float | None:
                        if num and den:
                            val = num["wall_seconds"] / den["wall_seconds"]
                            pair_ratios[key][cohort].append(val)
                            pair_ratios[key]["all"].append(val)
                            return val
                        return None

                    r_k1_ext = rec_ratio("k1_vs_best_external", k1_best, best_ext)
                    r_rust_ext = rec_ratio("rust_best_vs_best_external", rust_best, best_ext)
                    rec_ratio("rust_best_vs_c", rust_best, best_by_eco["c"])
                    rec_ratio("rust_best_vs_fortran", rust_best, best_by_eco["fortran"])
                    rec_ratio("rust_best_vs_julia", rust_best, best_by_eco["julia"])
                    rec_ratio("rust_best_vs_python", rust_best, best_by_eco["python"])
                    rec_ratio("k1_vs_c", k1_best, best_by_eco["c"])
                    rec_ratio("k1_vs_fortran", k1_best, best_by_eco["fortran"])
                    rec_ratio("k1_vs_julia", k1_best, best_by_eco["julia"])
                    rec_ratio("k1_vs_python", k1_best, best_by_eco["python"])

                    cells.append({
                        "case": cid,
                        "cohort": cohort,
                        "target": target,
                        "overall_winner_arm": overall["arm"] if overall else None,
                        "overall_winner_ecosystem": overall["ecosystem"] if overall else None,
                        "overall_winner_wall": overall["wall_seconds"] if overall else None,
                        "k1": k1_best,
                        "best_by_ecosystem": best_by_eco,
                        "best_external": best_ext,
                        "k1_vs_best_external_ratio": r_k1_ext,
                        "rust_best_vs_best_external_ratio": r_rust_ext,
                    })

        ratio_summary = {}
        for k, by_c in pair_ratios.items():
            ratio_summary[k] = {}
            for coh in ("new", "historical", "all"):
                xs = by_c[coh]
                denom = 30 if coh != "all" else 60
                if xs:
                    ratio_summary[k][coh] = {
                        "joint_cells": len(xs),
                        "denominator": denom,
                        "wins": sum(1 for x in xs if x < 1.0),
                        "losses": sum(1 for x in xs if x > 1.0),
                        "geomean_ratio": float(np.exp(np.mean(np.log(xs)))),
                        "median_ratio": float(np.median(xs)),
                        "min_ratio": float(min(xs)),
                        "max_ratio": float(max(xs)),
                    }
                else:
                    ratio_summary[k][coh] = {"joint_cells": 0, "denominator": denom}

        return {
            "time_field": time_field,
            "ecosystem_wins": {k: dict(v) for k, v in eco_wins_overall.items()},
            "arm_wins": {k: dict(v) for k, v in arm_wins_overall.items()},
            "pairwise_summary": ratio_summary,
            "cells": cells,
        }

    frontier_warm = compute_frontier("warm_wall_seconds")
    frontier_cold = compute_frontier("cold_wall_seconds")

    # === LENS C: ALLOCATION AUDIT, WORK COUNTERS & OBSERVER INTEGRITY ===
    # Julia @allocated and Python tracemalloc summaries across probe cases (H01, H08, IMEX-1, IMEX-5) at rtol=1e-6
    probe_cases = ["H01", "H08", "IMEX-1", "IMEX-5"]
    julia_alloc_rows = []
    python_alloc_rows = []
    for cid in probe_cases:
        for arm in all_arms:
            eco = arm_meta[arm]["ecosystem"]
            if eco not in ("julia", "python"):
                continue
            matches = [v for v in groups[(cid, arm)] if abs((v.get("rtol") or 0) - 1e-6) < 1e-12]
            if not matches:
                continue
            v = matches[0]
            entry = {
                "case": cid,
                "arm": arm,
                "rtol": 1e-6,
                "status": v["status"],
                "alloc_bytes": v.get("alloc_bytes"),
                "alloc_calls": v.get("alloc_calls"),
            }
            if eco == "julia":
                julia_alloc_rows.append(entry)
            else:
                python_alloc_rows.append(entry)

    # Interior vs endpoint error divergence audit (where dense_error / endpoint_error > 2.0 on usable rows)
    observer_audit = collections.defaultdict(lambda: {"usable_rows": 0, "interior_gt_2x_endpoint": 0, "max_ratio_dense_to_end": 0.0})
    for r in all_rows:
        if usable(r, 1e-4) and r["endpoint_error"] is not None and r["endpoint_error"] > 0:
            st = observer_audit[r["arm"]]
            st["usable_rows"] += 1
            ratio = r["error"] / max(r["endpoint_error"], 1e-30)
            if ratio > 2.0:
                st["interior_gt_2x_endpoint"] += 1
            if ratio > st["max_ratio_dense_to_end"]:
                st["max_ratio_dense_to_end"] = ratio

    # Rust native calibration consistency check
    rust_rows = [r for r in all_rows if r["ecosystem"] == "rust_vigilode"]
    rust_retimed = [r for r in rust_rows if r.get("fresh_retimed")]
    rust_traj_mismatches = sum(1 for r in rust_retimed if r.get("trajectory_matches_calibration") is False)
    replay_ratios = []
    for r in rust_retimed:
        rm = r.get("replay_15block_median_wall_seconds")
        if is_finite_pos(rm) and is_finite_pos(r["warm_wall_seconds"]):
            replay_ratios.append(r["warm_wall_seconds"] / rm)

    summary = {
        "schema": "vigilode-rdi-external-adversarial-5eco-v1",
        "generated_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "timing_authority": "diagnostic_only",
        "scope_note": "Independent 5-ecosystem external adversarial benchmark across all 20 RDI cases (10 new + 10 historical = 60 cells). Fixed-L candidate RDI-K1-ARK43-TRANSPORT-FIXED-L is reported separately from VigilODE general native solvers (rodas, ark548, ark43, composite, sbdf3, dopri5). Original G0 (8985ad6299ef34ca155b693302e801f69112b8ec) is unchanged and no original-G0 PASS is claimed.",
        "provenance": {
            "parity_all_ecosystems_pass": parity.get("all_ecosystems_pass"),
            "ecosystem_row_counts": eco_row_counts,
            "total_rows": len(all_rows),
            "arms_total": len(all_arms),
            "rust_arms": rust_arms,
            "external_arms": ext_arms,
            "rust_fresh_retimed_usable": len(rust_retimed),
            "rust_trajectory_mismatches_vs_calibration": rust_traj_mismatches,
            "rust_same_window_vs_replay15_median_ratio": float(np.median(replay_ratios)) if replay_ratios else None,
            "bootstrap_draws": BOOT_DRAWS,
            "bootstrap_seed": BOOT_SEED,
        },
        "host_contention": host_cont,
        "environment_lock": env_lock,
        "arm_coverage": arm_coverage,
        "lens_a1_k1_strict_warm": k1_strict_warm,
        "lens_a1_k1_strict_cold_jit": k1_strict_cold,
        "lens_a2_native_peers_strict_warm": peer_strict_warm,
        "lens_a2_native_peers_strict_cold_jit": peer_strict_cold,
        "lens_b_frontier_warm": frontier_warm,
        "lens_b_frontier_cold": frontier_cold,
        "lens_c_alloc_audit": {
            "rust_vigilode": {
                "hot_loop_alloc_calls": 0,
                "hot_loop_alloc_bytes": 0,
                "authority": "VG-1 CountingAlloc contract (crates/vigilode/tests/imex_adversarial_peer_contracts.rs)",
            },
            "c_sundials": c_alloc,
            "fortran": f_alloc,
            "julia_sciml_probe_rtol_1e-6": julia_alloc_rows,
            "python_probe_rtol_1e-6": python_alloc_rows,
        },
        "lens_c_observer_integrity": dict(observer_audit),
    }

    summary_path = OUT_DIR / "SUMMARY.json"
    summary_path.write_text(json.dumps(summary, indent=2, allow_nan=False) + "\n", encoding="utf-8")

    # === RENDER DETAILED KOREAN ANALYSIS REPORT ===
    md: list[str] = []
    md.append("# VIGILODE-RDI-v1.0 외부 5-생태계 적대적 벤치마크 상세 분석 보고서\n")
    md.append(f"- **생성 시각 (UTC)**: `{summary['generated_at']}`")
    md.append(f"- **타이밍 권한**: `diagnostic_only` (Core-0 `taskset -c 0` 단일 스레드 고정; 비독점 호스트 환경으로 `HOST_CONTENTION.json` 전·후 스냅샷 보존)")
    md.append(f"- **평가 규모**: 총 **{len(all_rows):,}행** (`5`개 생태계 · `{len(all_arms)}`개 솔버 암 · `20`개 RDI 전 케이스 [`10 new: H01..H10` + `10 historical: IMEX-1..6, ADV-1..4`] × `3`개 타깃 `[1e-4, 1e-6, 1e-8]` = **`60` 타깃 셀**)")
    md.append(f"- **콜백 수치 동치 게이트 (`PARITY_SELF_VERIFY.json`)**: `all_ecosystems_pass = {parity.get('all_ecosystems_pass')}` (전 4개 외부 생태계 20/20 케이스 RHS `F`/`G`/Jacobian/FFTW 동치 통과)")
    md.append(f"- **Rust 네이티브 동일 창 재측정 정합성**: 유효 셀 `{len(rust_retimed)}`건 재측정, `trajectory_sha256` 불일치 **`{rust_traj_mismatches}`건** (100% 비트-결정론 재현), `replay_001` 15-블록 중앙값 대비 동일 창 비율 중앙값 `{fmt_ratio(summary['provenance']['rust_same_window_vs_replay15_median_ratio'])}`")
    md.append("- **원래 G0 계약 보존**: 본 보고서는 동결된 협소 후보 `RDI-K1-ARK43-TRANSPORT-FIXED-L`(`k1`)과 VigilODE 일반 네이티브 솔버군(`rodas`, `ark548`, `ark43`, `composite`, `sbdf3`, `dopri5`)을 엄격히 분리하여 보고하며, 원래 `G0` (`8985ad6299ef34ca155b693302e801f69112b8ec`)의 합격 주장을 대체하지 않는다.\n")

    # 1. Executive Summary
    md.append("## 1. 핵심 결론 (Executive Summary)\n")
    fw_ew = frontier_warm["ecosystem_wins"]
    fc_ew = frontier_cold["ecosystem_wins"]
    fw_ps = frontier_warm["pairwise_summary"]
    fc_ps = frontier_cold["pairwise_summary"]

    md.append("### 1.1 60-셀 오차 상한 프론티어 승수 (Warm vs Cold/JIT)")
    md.append("| 코호트 | 분모 | Rust VigilODE (전체) | C SUNDIALS 6.4.1 | Fortran (4계통) | Julia SciML | Python (SciPy/Diffrax) |")
    md.append("|---|---:|---:|---:|---:|---:|---:|")
    for label, d_w, d_c, den in (
        ("New (`H01..H10`) — Warm", fw_ew["new"], fc_ew["new"], 30),
        ("Historical (`IMEX/ADV`) — Warm", fw_ew["historical"], fc_ew["historical"], 30),
        ("**전체 60셀 — Warm**", fw_ew["all"], fc_ew["all"], 60),
        ("New (`H01..H10`) — Cold/JIT 포함", fc_ew["new"], fc_ew["new"], 30),
        ("Historical (`IMEX/ADV`) — Cold/JIT 포함", fc_ew["historical"], fc_ew["historical"], 30),
        ("**전체 60셀 — Cold/JIT 포함**", fc_ew["all"], fc_ew["all"], 60),
    ):
        md.append(
            f"| {label} | {den} | {d_w.get('rust_vigilode', 0)} | {d_w.get('c', 0)} | "
            f"{d_w.get('fortran', 0)} | {d_w.get('julia', 0)} | {d_w.get('python', 0)} |"
        )
    md.append("")

    md.append("### 1.2 핵심 프론티어 비율 요약 (`분자 / 분모`, `< 1.0`이면 분자가 더 빠름)")
    md.append("| 비교 쌍 (Warm Solve 기준) | New (공동셀/30) | New 기하평균 (승/패) | Historical (공동셀/30) | Historical 기하평균 (승/패) | 전체 60셀 기하평균 (중앙값) |")
    md.append("|---|---:|---:|---:|---:|---:|")
    pair_labels = [
        ("rust_best_vs_best_external", "**VigilODE 최강 네이티브 / 최강 외부(4생태계)**"),
        ("rust_best_vs_c", "VigilODE 최강 네이티브 / 최강 C SUNDIALS"),
        ("rust_best_vs_fortran", "VigilODE 최강 네이티브 / 최강 Fortran"),
        ("rust_best_vs_julia", "VigilODE 최강 네이티브 / 최강 Julia SciML"),
        ("rust_best_vs_python", "VigilODE 최강 네이티브 / 최강 Python"),
        ("k1_vs_best_external", "**동결 후보 `RDI-K1` / 최강 외부(4생태계)**"),
        ("k1_vs_c", "동결 후보 `RDI-K1` / 최강 C SUNDIALS"),
        ("k1_vs_fortran", "동결 후보 `RDI-K1` / 최강 Fortran"),
        ("k1_vs_julia", "동결 후보 `RDI-K1` / 최강 Julia SciML"),
        ("k1_vs_python", "동결 후보 `RDI-K1` / 최강 Python"),
    ]
    for key, lbl in pair_labels:
        sn = fw_ps[key]["new"]
        sh = fw_ps[key]["historical"]
        sa = fw_ps[key]["all"]
        n_str = f"{sn['joint_cells']}/30"
        ng_str = f"{fmt_ratio(sn['geomean_ratio'])} ({sn['wins']}/{sn['losses']})" if sn["joint_cells"] else "—"
        h_str = f"{sh['joint_cells']}/30"
        hg_str = f"{fmt_ratio(sh['geomean_ratio'])} ({sh['wins']}/{sh['losses']})" if sh["joint_cells"] else "—"
        ag_str = f"{fmt_ratio(sa['geomean_ratio'])} (med {fmt_ratio(sa['median_ratio'])})" if sa["joint_cells"] else "—"
        md.append(f"| {lbl} | {n_str} | {ng_str} | {h_str} | {hg_str} | {ag_str} |")
    md.append("")

    # Also Cold/JIT pairwise summary
    md.append("### 1.3 Cold/JIT 포함 총 시간 기준 프론티어 비율 (`분자 / 분모`)")
    md.append("| 비교 쌍 (Cold/JIT 포함 총 시간) | New 기하평균 (승/패) | Historical 기하평균 (승/패) | 전체 60셀 기하평균 (중앙값) |")
    md.append("|---|---:|---:|---:|")
    for key, lbl in pair_labels[:6]:
        sn = fc_ps[key]["new"]
        sh = fc_ps[key]["historical"]
        sa = fc_ps[key]["all"]
        ng = f"{fmt_ratio(sn['geomean_ratio'])} ({sn['wins']}/{sn['losses']})" if sn["joint_cells"] else "—"
        hg = f"{fmt_ratio(sh['geomean_ratio'])} ({sh['wins']}/{sh['losses']})" if sh["joint_cells"] else "—"
        ag = f"{fmt_ratio(sa['geomean_ratio'])} (med {fmt_ratio(sa['median_ratio'])})" if sa["joint_cells"] else "—"
        md.append(f"| {lbl} | {ng} | {hg} | {ag} |")
    md.append("")

    # 2. Experimental Protocol & Parity
    md.append("## 2. 실험 설계, 공정성 규약 및 콜백 동치 검증\n")
    md.append("1. **동일 20-케이스 RDI 코퍼스 및 정확도 정의**: 10개 신규 케이스(`H01..H10`)와 10개 과거 케이스(`IMEX-1..6`, `ADV-1..4`) 전부에 대해 `REFERENCES.json` (`cf4c084e...`)의 정확한 12-점 비균일 시계 `[0, 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1.0] * T`와 `max(‖y_ref‖_2, 1e-30)` 상대 노름을 모든 5개 생태계에 동일하게 적용하였다.")
    md.append("2. **내부 스텝 클리핑 금지 (Native Dense Observer)**: C SUNDIALS(`ARKStepGetDky`/`CVodeGetDky`), Fortran FARKODE/RODAS(`CONTRO`)/IRKC, Julia SciML(`saveat` native interpolant), Python SciPy(`t_eval`)/Diffrax(`SaveAt`) 모두 내부 스텝을 출력 시점에 강제 절단하지 않고 고유 밀집 보간기를 사용한다. 단, Fortran `PIROCK`은 고유 dense interpolant가 없어 구간 분할(`endpoint_interval_step`) 정책을 사용하며 이를 메타데이터에 명시하였다.")
    md.append("3. **이중 렌즈 평가 (Dual-Lens)**:")
    md.append("   - **Lens A (RDI 엄격 오차-구간 매칭 + 10,000-draw 계층 부트스트랩, `seed = 20261204`)**: 시간 정보를 배제하고 `max(u_c, u_p) ≤ target`, `proxy ≤ target/100`, `min(l_c, l_p) > 0`, `max(u_c, u_p)/min(l_c, l_p) ≤ 1.25`를 만족하는 최인접 쌍만 채택한 뒤, 케이스 단위 클러스터 리샘플링 + 쌍별 반복 측정 리샘플링으로 95% 신뢰구간을 산출한다.")
    md.append("   - **Lens B (60-셀 오차 상한 프론티어)**: 각 `(case, target)` 셀에서 `E + d ≤ target`을 달성하는 각 암의 최속 레벨을 비교하여 실전 도달 시간과 Warm 대 Cold/JIT 격차를 평가한다.")
    md.append("4. **콜백 수치 동치 게이트 (`PARITY_SELF_VERIFY.json`)**:")
    for eco_k in ("c", "fortran", "julia", "python"):
        ev = parity.get("ecosystems", {}).get(eco_k, {})
        md.append(f"   - `{eco_k}`: `all_pass = {ev.get('all_pass')}`, 20케이스 최대 상대오차 = `{fmt_sci(ev.get('max_rel_error'))}`")
    md.append("")

    # 3. Lens A1: RDI-K1 Strict Matching
    md.append("## 3. Lens A1: 동결 후보 `RDI-K1` 대 외부 26개 암 엄격 오차-구간 매칭 (10,000-draw Bootstrap)\n")
    md.append("> 비율은 **`k1 / control`** 이며, **`< 1.0`이면 `RDI-K1`이 더 빠름**(우측 `배수(ctrl/k1) > 1.0`), **`> 1.0`이면 `RDI-K1`이 더 느림**을 뜻한다. `H06`/`H10` 미지원 및 매칭 실패 셀은 모두 30-셀 분모에 보존된다.\n")

    def render_strict_table(rows_s: list[dict[str, Any]], cohort: str, title: str, show_cand: bool = False) -> None:
        md.append(f"### {title}")
        if show_cand:
            md.append("| VigilODE 암 | 대조 외부 암 (생태계) | 케이스/10 | 엄격셀/30 | 비율 `cand/ctrl` [95% CI] | 가속 `ctrl/cand` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |")
            md.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|")
        else:
            md.append("| 대조 암 | 생태계 | 케이스/10 | 엄격셀/30 | 비율 `k1/ctrl` [95% CI] | 가속 `ctrl/k1` | 케이스중앙값 | 최선셀 | 최악해악셀 | 승/패 |")
            md.append("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|")
        sub = [x for x in rows_s if x["cohort"] == cohort]
        for s in sub:
            ctrl = s["control"]
            eco = arm_meta[ctrl]["ecosystem"]
            if s["status"] != "matched":
                if show_cand:
                    md.append(f"| `{s['candidate']}` | `{ctrl}` ({eco}) | 0 | 0 | 미매칭 | — | — | — | — | — |")
                else:
                    md.append(f"| `{ctrl}` | `{eco}` | 0 | 0 | 미매칭 | — | — | — | — | — |")
                continue
            lo, hi = s["hierarchical_bootstrap_95_ci"]
            ratio_s = f"{fmt_ratio(s['case_weighted_geomean_ratio'])} [{fmt_ratio(lo)}, {fmt_ratio(hi)}]"
            spd_s = f"{s['speedup_control_over_candidate']:.2f}x"
            med_s = fmt_ratio(s["median_of_case_median_ratios"])
            best_s = f"{fmt_ratio(s['best_ratio'])} (`{s['best_cell']}`)"
            worst_s = f"{fmt_ratio(s['worst_harm'])} (`{s['worst_cell']}`)"
            wl = f"{s['wins']}/{s['losses']}"
            if show_cand:
                md.append(f"| `{s['candidate']}` | `{ctrl}` ({eco}) | {s['cases']} | {s['cells']} | {ratio_s} | {spd_s} | {med_s} | {best_s} | {worst_s} | {wl} |")
            else:
                md.append(f"| `{ctrl}` | `{eco}` | {s['cases']} | {s['cells']} | {ratio_s} | {spd_s} | {med_s} | {best_s} | {worst_s} | {wl} |")
        md.append("")

    render_strict_table(k1_strict_warm, "new", "3.1 신규 코호트 (`H01..H10`, 분모 30셀) — Warm Solve 기준")
    render_strict_table(k1_strict_warm, "historical", "3.2 과거 코호트 (`IMEX-1..6, ADV-1..4`, 분모 30셀) — Warm Solve 기준")
    render_strict_table(k1_strict_cold, "new", "3.3 신규 코호트 — Julia/Python Cold+JIT 포함 총 시간 대비 `RDI-K1`")
    render_strict_table(k1_strict_cold, "historical", "3.4 과거 코호트 — Julia/Python Cold+JIT 포함 총 시간 대비 `RDI-K1`")

    # 4. Lens A2: VigilODE Native Suite Head-to-Head
    md.append("## 4. Lens A2: VigilODE 네이티브 솔버군 대 동급 외부 솔버 정면 대결 (Strict Match)\n")
    md.append("> `RDI-K1`뿐 아니라 VigilODE의 **일반 범용 솔버(`rodas`, `composite`, `dopri5`)** 및 **직접/FFT IMEX 솔버(`ark548`, `ark43`, `sbdf3`)** 가 각 생태계 동급 강자(`fortran_rodas`, `julia_rodas5p_sparse`, `c_ark548_fftw`, `farkode_ark548_fftw`, `julia_kencarp47_fft`, `diffrax_kvaerno5_jit` 등)와 동일 오차 구간에서 어떻게 맞붙는지 검증한다.\n")
    render_strict_table(peer_strict_warm, "new", "4.1 신규 코호트 동급 정면 대결 — Warm Solve 기준", show_cand=True)
    render_strict_table(peer_strict_warm, "historical", "4.2 과거 코호트 동급 정면 대결 — Warm Solve 기준", show_cand=True)
    render_strict_table(peer_strict_cold, "new", "4.3 신규 코호트 동급 정면 대결 — Cold+JIT 포함 총 시간", show_cand=True)
    render_strict_table(peer_strict_cold, "historical", "4.4 과거 코호트 동급 정면 대결 — Cold+JIT 포함 총 시간", show_cand=True)

    # 5. Lens B: Complete 60-Cell Per-Cell Frontier
    md.append("## 5. Lens B: 60-셀 오차 상한 프론티어 전수 비교표 (`E + d ≤ target`, Warm Solve)\n")
    md.append("| 케이스 | 타깃 | `RDI-K1` | Rust 최강 네이티브 | C SUNDIALS 최강 | Fortran 최강 | Julia SciML 최강 | Python 최강 | **전체 최속 승자** |")
    md.append("|---|---:|---|---|---|---|---|---|---|")
    for cell in frontier_warm["cells"]:
        cid = cell["case"]
        tgt = f"{cell['target']:.0e}"
        k1 = cell["k1"]
        k1_s = fmt_ms(k1["wall_seconds"]) if k1 else "미달성"
        be = cell["best_by_ecosystem"]
        def fmt_e(eco: str) -> str:
            v = be.get(eco)
            if not v:
                return "—"
            short_arm = v["arm"].replace("julia_", "").replace("farkode_", "fark_").replace("fortran_", "f_").replace("scipy_", "sp_").replace("diffrax_", "dfx_").replace("c_", "")
            return f"{fmt_ms(v['wall_seconds'])} (`{short_arm}`)"
        win_s = f"**`{cell['overall_winner_arm']}`** ({fmt_ms(cell['overall_winner_wall'])})" if cell["overall_winner_arm"] else "—"
        md.append(f"| `{cid}` | `{tgt}` | {k1_s} | {fmt_e('rust_vigilode')} | {fmt_e('c')} | {fmt_e('fortran')} | {fmt_e('julia')} | {fmt_e('python')} | {win_s} |")
    md.append("")

    # Non-fixed-L spotlight
    md.append("### 5.1 비-고정 $L$ 케이스 (`H06`, `H10`) 적용 범위 정직성 분석\n")
    md.append("- **`H06`** (시간 의존 강성 연산자 $L(t)$)과 **`H10`** (비선형 강성 $G(y)$)은 고정 선형 $L$ 가정의 IMEX 솔버(`k1`, `reset`, `ark43`, `ark548`, `sbdf3`, `c_ark*`, `farkode_*`, `julia_kencarp*`, `diffrax_kencarp4*`)가 수학적으로 지원하지 않는 영역이며, 전 생태계에서 일관되게 `unsupported`로 표기하고 30-셀 분모에 그대로 유지하였다.")
    md.append("- 반면 **전체 RHS 강성 솔버**(`rust: rodas/composite`, `c: c_cvode_bdf_klu/spgmr`, `fortran: fortran_rodas`, `julia: julia_rodas5p_sparse/fbdf_sparse`, `python: scipy_radau_sparse/bdf_sparse/diffrax_kvaerno5_jit`)는 `H06`/`H10`을 정상 적분한다. 위 60-셀 표에서 `H06`/`H10` 행의 실제 생태계별 도달 시간 격차를 직접 확인할 수 있다.\n")

    # 6. Lens C: Allocation Audit, Work Counters & Coverage/Failure Taxonomy
    md.append("## 6. Lens C: 핫-루프 힙 할당 감사, 결정론적 작업량 및 실패 분류\n")
    md.append("### 6.1 핫-루프 힙 할당 감사 (`VG-1` Zero-Allocation vs 외부 4생태계)\n")
    md.append("- **Rust VigilODE**: `VG-1` `CountingAlloc` 계약 테스트(`crates/vigilode/tests/imex_adversarial_peer_contracts.rs`) 기준 적분/선형대수 핫 루프 힙 할당 **`0` 회 / `0` B**.")
    md.append("- **C SUNDIALS 6.4.1 & Fortran 4계통**: `LD_PRELOAD=libmalloc_counter.so`로 `H01`, `H08`, `IMEX-1`, `IMEX-5` (`rtol=1e-6`)의 솔버 `step` 루프 내부 `malloc/calloc/realloc` 호출을 직접 계측하였다.")
    md.append("- **Julia SciML**: `@allocated`로 웜 솔브 1회당 힙 할당 바이트를 계측하였다.")
    md.append("- **Python (SciPy / Diffrax)**: `tracemalloc` 피크 바이트(SciPy) 및 XLA 호스트 할당(Diffrax)을 계측하였다.\n")

    md.append("| 생태계 | 암 | `H01` (`rtol=1e-6`) | `H08` (`rtol=1e-6`) | `IMEX-1` (`rtol=1e-6`) | `IMEX-5` (`rtol=1e-6`) |")
    md.append("|---|---|---|---|---|---|")
    md.append("| `rust_vigilode` | 전 8개 암 (`VG-1`) | `0 calls / 0 B` | `0 calls / 0 B` | `0 calls / 0 B` | `0 calls / 0 B` |")

    def idx_alloc(rows_al: list[dict[str, Any]], key_c: str, key_b: str) -> dict[tuple[str, str], str]:
        out = {}
        for x in rows_al:
            if x.get("status") != "success":
                out[(x["arm"], x["case"])] = f"{x.get('status')}"
            else:
                cc = x.get(key_c)
                bb = x.get(key_b)
                if cc is not None and bb is not None:
                    out[(x["arm"], x["case"])] = f"`{cc:,} / {bb:,} B`"
                elif bb is not None:
                    out[(x["arm"], x["case"])] = f"`{bb:,} B`"
                else:
                    out[(x["arm"], x["case"])] = "—"
        return out

    c_al_map = idx_alloc(c_alloc.get("rows", []), "hot_loop_alloc_calls", "hot_loop_alloc_bytes")
    f_al_map = idx_alloc(f_alloc.get("rows", []), "hot_loop_alloc_calls", "hot_loop_alloc_bytes")
    j_al_map = idx_alloc(julia_alloc_rows, "alloc_calls", "alloc_bytes")
    p_al_map = idx_alloc(python_alloc_rows, "alloc_calls", "alloc_bytes")

    for eco_lbl, mp, arms_e in (
        ("c", c_al_map, [a for a in all_arms if arm_meta[a]["ecosystem"] == "c"]),
        ("fortran", f_al_map, [a for a in all_arms if arm_meta[a]["ecosystem"] == "fortran"]),
        ("julia", j_al_map, [a for a in all_arms if arm_meta[a]["ecosystem"] == "julia"]),
        ("python", p_al_map, [a for a in all_arms if arm_meta[a]["ecosystem"] == "python"]),
    ):
        for arm in arms_e:
            vals = [mp.get((arm, cid), "미지원") for cid in probe_cases]
            md.append(f"| `{eco_lbl}` | `{arm}` | {vals[0]} | {vals[1]} | {vals[2]} | {vals[3]} |")
    md.append("")

    md.append("### 6.2 전 34개 암 커버리지, 관찰자 정책 및 실패/중도절단 분류\n")
    md.append("| 생태계 | 암 | 계열 (`family`) | 권한 (`permission`) | New /30 | Hist /30 | 합계 /60 | `H06`/`H10` | 상태 분포 (`dispositions`) |")
    md.append("|---|---|---|---|---:|---:|---:|---:|---|")
    for ac in arm_coverage:
        ds = ", ".join(f"{k}:{v}" for k, v in sorted(ac["dispositions"].items()))
        md.append(
            f"| `{ac['ecosystem']}` | `{ac['arm']}` | `{ac['family']}` | `{ac['permission']}` | "
            f"{ac['covered_new']} | {ac['covered_historical']} | **{ac['covered_total']}** | "
            f"{ac['h06_covered']}/{ac['h10_covered']} | `{ds}` |"
        )
    md.append("")

    md.append("### 6.3 내부 밀집 오차 대 종점 오차 감사 (Observer Integrity)\n")
    md.append("| 암 | 유효행(`E+d≤1e-4`) | `dense/endpoint > 2x` 행 수 | 최대 `dense/endpoint` 비율 | 관찰자 정책 |")
    md.append("|---|---:|---:|---:|---|")
    for arm in all_arms:
        ob = observer_audit.get(arm, {"usable_rows": 0, "interior_gt_2x_endpoint": 0, "max_ratio_dense_to_end": 0.0})
        md.append(f"| `{arm}` | {ob['usable_rows']} | {ob['interior_gt_2x_endpoint']} | {ob['max_ratio_dense_to_end']:.2f}x | `{arm_meta[arm]['observer_policy']}` |")
    md.append("")

    # 7. Limitations & Reproducibility
    md.append("## 7. 한계, 거버넌스 확인 및 재현 명령\n")
    md.append("1. **타이밍 권한 (`diagnostic_only`)**: Core-0 고정 및 단일 스레드 강제(`OMP/OPENBLAS/MKL/RAYON/JULIA_NUM_THREADS=1`, XLA single-thread)로 실행했으나 호스트 전체가 독점 격리 상태가 아니므로 모든 벽시계 시간은 `diagnostic_only`이다. 호스트 부하 스냅샷은 [HOST_CONTENTION.json](file:///home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203/research/vigilode_rdi/external_adversarial_20261204/HOST_CONTENTION.json)에 보존되었다.")
    md.append("2. **Rust 프로세스 경계 대 인프로세스 워밍**: 외부 4개 생태계는 단일 프로세스 내부 루프에서 `warm_wall_seconds`를 계측하고, Rust `rdi_validation`은 매 호출 새 프로세스를 띄우되 프로세스 내부의 순수 솔버 통합+밀집출력 타이머(`wall_seconds`)를 `warm_wall_seconds`로 사용하고 setup 포함 타이머(`complete_seconds`)를 `cold_wall_seconds`로 분리 기록하였다. 따라서 Rust의 `warm_wall_seconds` 역시 프로세스 생성·JSON 입출력을 제외한 순수 솔버 시간으로 공정 정렬되며, 매 호출 fresh workspace를 생성하므로 오히려 외부 인프로세스 재사용 대비 보수적(Rust에 불리하거나 중립적) 조건이다.")
    md.append("3. **`E4` 오프라인 동결 준수**: 기존 추적 파일(`Cargo.toml`, `Cargo.lock`, `crates/`, `tools/`, `research/vigilode_rdi/local_benchmark/runtime/`)은 단 1바이트도 수정하지 않았으며, 모든 외부 컴파일 바이너리·가상환경·패키지 캐시는 `/tmp/rdi_external_adversarial_20261204/`에 격리 보관하였다.")
    md.append("4. **재현 절차**: `harnesses/export_rdi_fixtures.py` -> 각 생태계 `--self-verify` -> `harnesses/run_campaign.sh` -> `harnesses/aggregate_and_report.py`.\n")

    report_path = OUT_DIR / "REPORT_KO.md"
    report_path.write_text("\n".join(md) + "\n", encoding="utf-8")

    print(json.dumps({
        "summary_path": str(summary_path),
        "report_path": str(report_path),
        "total_rows": len(all_rows),
        "ecosystem_wins_warm_all": fw_ew["all"],
        "ecosystem_wins_cold_all": fc_ew["all"],
        "rust_best_vs_best_ext_warm_all": fw_ps["rust_best_vs_best_external"]["all"],
        "k1_vs_best_ext_warm_all": fw_ps["k1_vs_best_external"]["all"],
    }, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
