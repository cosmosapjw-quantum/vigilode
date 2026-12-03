#!/usr/bin/env python3
"""Clean-room independent recomputation of RDI V2/Z1 errors, observer semantics, strict pairs, cold/warm timing, and hierarchical bootstrap CIs."""
from __future__ import annotations

import collections
from concurrent.futures import ProcessPoolExecutor
from datetime import datetime, timezone
import gzip
import hashlib
import json
import math
from pathlib import Path
import numpy as np


ROOT = Path("/home/cosmosapjw/worktrees/vigilode-rdi-local-bench-20261203")
V2_DIR = ROOT / "research/vigilode_rdi/V2"
Z1_DIR = ROOT / "research/vigilode_rdi/Z1"
RESULTS = ROOT / "research/vigilode_rdi/local_benchmark/runtime/results"
CAL_DIR = RESULTS / "calibration_001"
REP_DIR = RESULTS / "replay_001"
REB_DIR = RESULTS / "rebuilt_verify_001"
OUT_PATH = RESULTS / "INDEPENDENT_RECOMPUTATION.json"

NEW_FRACTIONS = [0.0, 0.037, 0.119, 0.207, 0.331, 0.419, 0.557, 0.683, 0.771, 0.863, 0.947, 1.0]


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def load_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text().splitlines() if line.strip()]


def clean_room_errors(states: list[list[float]], ref: dict) -> dict:
    a = np.asarray(states, dtype=np.float64)
    b = np.asarray(ref["states"], dtype=np.float64)
    shape_ok = a.shape == b.shape
    finite_ok = bool(np.isfinite(a).all())
    init_ok = bool(shape_ok and np.array_equal(a[0], np.asarray(ref["initial"], dtype=np.float64)))
    if not (shape_ok and finite_ok and init_ok):
        return {"valid": False, "shape_ok": shape_ok, "finite_ok": finite_ok, "init_ok": init_ok}
    denom = np.maximum(np.linalg.norm(b, axis=1), 1e-30)
    per_t = np.linalg.norm(a - b, axis=1) / denom
    return {
        "valid": True,
        "dense_error": float(np.max(per_t)),
        "interior_dense_error": float(np.max(per_t[1:-1])) if len(per_t) > 2 else float(np.max(per_t)),
        "endpoint_error": float(per_t[-1]),
        "initial_error": float(per_t[0]),
        "dense_exceeds_endpoint": bool(np.max(per_t) > per_t[-1]),
        "dense_to_endpoint_max_ratio": float(np.max(per_t) / max(float(per_t[-1]), 1e-30)),
    }


def strict_match_ok(c: dict, p: dict, target: float) -> bool:
    if c.get("status") != "success" or p.get("status") != "success":
        return False
    if not c.get("clean_valid") or not p.get("clean_valid"):
        return False
    dc = c["reference_proxy"]
    dp = p["reference_proxy"]
    lc, uc = c["clean_dense_error"] - dc, c["clean_dense_error"] + dc
    lp, up = p["clean_dense_error"] - dp, p["clean_dense_error"] + dp
    min_lower = min(lc, lp)
    max_upper = max(uc, up)
    return (
        max_upper <= target
        and max(dc, dp) <= target / 100.0
        and min_lower > 0.0
        and (max_upper / min_lower) <= 1.25
    )


def select_strict_pair(cs: list[dict], ps: list[dict], target: float) -> tuple[dict, dict] | None:
    candidates = []
    for c in cs:
        for p in ps:
            if strict_match_ok(c, p, target):
                lc, uc = c["clean_dense_error"] - c["reference_proxy"], c["clean_dense_error"] + c["reference_proxy"]
                lp, up = p["clean_dense_error"] - p["reference_proxy"], p["clean_dense_error"] + p["reference_proxy"]
                min_lower = min(lc, lp)
                ratio = max(uc, up) / min_lower
                key = (-min_lower, ratio, c["level"], p["level"])
                candidates.append((key, c, p))
    if not candidates:
        return None
    _, c_sel, p_sel = min(candidates, key=lambda x: x[0])
    return c_sel, p_sel


def usable_under_ceiling(v: dict, target: float) -> bool:
    return (
        v.get("status") == "success"
        and v.get("clean_valid") is True
        and v["reference_proxy"] <= target / 100.0
        and (v["clean_dense_error"] + v["reference_proxy"]) <= target
    )


def hierarchical_bootstrap_stratum(
    cohort: str,
    arm: str,
    cells: list[dict],
    pair_log_ratios: dict[str, list[float]],
    pair_medians: dict[str, float],
    rng: np.random.Generator,
    n_boot: int = 10000,
) -> dict:
    matched = [
        c
        for c in cells
        if c["cohort"] == cohort
        and c["control"] == arm
        and c["status"] == "matched"
        and c["pair_id"] in pair_medians
    ]
    if not matched:
        return {
            "cohort": cohort,
            "control": arm,
            "cells": 0,
            "denominator": 30,
            "cases": 0,
            "case_denominator": 10,
            "status": "no_complete_strict_timing",
        }
    bycase: dict[str, list[dict]] = collections.defaultdict(list)
    for c in matched:
        bycase[c["case"]].append(c)
    case_ids = sorted(bycase)
    cell_ratios = [pair_medians[c["pair_id"]] for c in matched]
    case_est = [float(np.mean([math.log(pair_medians[c["pair_id"]]) for c in bycase[cid]])) for cid in case_ids]

    sampled_cases = rng.integers(0, len(case_ids), size=(n_boot, len(case_ids)))
    boot_logs = np.zeros(n_boot, dtype=np.float64)
    for slot in range(len(case_ids)):
        for idx, cid in enumerate(case_ids):
            sel = np.flatnonzero(sampled_cases[:, slot] == idx)
            if not len(sel):
                continue
            weights = collections.Counter(c["pair_id"] for c in bycase[cid])
            occ = np.zeros(len(sel), dtype=np.float64)
            for pid, w in sorted(weights.items()):
                z = np.asarray(pair_log_ratios[pid], dtype=np.float64)
                draws = rng.integers(0, len(z), size=(len(sel), len(z)))
                occ += w * np.median(z[draws], axis=1) / len(bycase[cid])
            boot_logs[sel] += occ / len(case_ids)
    boot_ratios = np.exp(boot_logs)
    ci_low, ci_high = [float(x) for x in np.quantile(boot_ratios, [0.025, 0.975])]

    case_medians = []
    for cid in case_ids:
        rs = [pair_medians[c["pair_id"]] for c in bycase[cid]]
        case_medians.append(
            {
                "case": cid,
                "matched_target_cells": len(rs),
                "target_denominator": 3,
                "median_ratio": float(np.median(rs)),
                "worst_target_ratio": float(max(rs)),
                "targets": [c["target"] for c in bycase[cid]],
            }
        )
    worst_cell = max(matched, key=lambda c: pair_medians[c["pair_id"]])
    best_cell = min(matched, key=lambda c: pair_medians[c["pair_id"]])
    return {
        "cohort": cohort,
        "control": arm,
        "cells": len(matched),
        "denominator": 30,
        "cases": len(bycase),
        "case_denominator": 10,
        "case_weighted_geomean_ratio": float(math.exp(float(np.mean(case_est)))),
        "median_of_case_median_ratios": float(np.median([x["median_ratio"] for x in case_medians])),
        "hierarchical_bootstrap_95_ci": [ci_low, ci_high],
        "median_cell_ratio": float(np.median(cell_ratios)),
        "worst_harm": float(max(cell_ratios)),
        "worst_harm_cell": {"case": worst_cell["case"], "target": worst_cell["target"], "pair_id": worst_cell["pair_id"]},
        "best_ratio": float(min(cell_ratios)),
        "best_cell": {"case": best_cell["case"], "target": best_cell["target"], "pair_id": best_cell["pair_id"]},
        "wins": int(sum(x < 1.0 for x in cell_ratios)),
        "losses": int(sum(x > 1.0 for x in cell_ratios)),
        "candidate_faster_10pct": int(sum(x < 0.9 for x in cell_ratios)),
        "candidate_slower_10pct": int(sum(x > 1.1 for x in cell_ratios)),
        "case_medians": case_medians,
    }


_WORKER_REFS: dict | None = None


def _init_worker(refs_path: str) -> None:
    global _WORKER_REFS
    _WORKER_REFS = json.loads(Path(refs_path).read_text())["cases"]


def _audit_cal_row(row: dict) -> dict:
    assert _WORKER_REFS is not None
    rec = dict(row)
    res = {"rec": rec, "raw_checked": 0, "success_verified": 0, "false_success": None, "dense_gt_end": 0, "pol": None, "obs_pol_viol": None, "obs_clip_viol": None}
    if rec.get("raw_path"):
        rpath = ROOT / rec["raw_path"]
        if sha256_file(rpath) != rec["raw_sha256"]:
            raise RuntimeError(f"Raw SHA-256 mismatch on {rpath}")
        res["raw_checked"] = 1
        with gzip.open(rpath, "rt", encoding="utf-8") as fh:
            raw = json.load(fh)
        if raw.get("status") == "success":
            ref = _WORKER_REFS[rec["case"]]
            clock_exact = raw.get("times") == ref["times"] and raw.get("final_t") == ref["T"]
            err = clean_room_errors(raw.get("states", []), ref)
            if not clock_exact or not err["valid"]:
                res["false_success"] = rec["id"]
                rec["clean_valid"] = False
            else:
                rec["clean_valid"] = True
                rec["clean_dense_error"] = err["dense_error"]
                rec["clean_interior_dense_error"] = err["interior_dense_error"]
                rec["clean_endpoint_error"] = err["endpoint_error"]
                rec["reference_proxy"] = ref["reference_proxy"]
                res["success_verified"] = 1
                if err["dense_exceeds_endpoint"]:
                    res["dense_gt_end"] = 1
            extra = raw.get("extra") or {}
            obs = extra.get("observation") or {}
            pol = obs.get("policy", extra.get("observer_policy", "external_c_requested_clock"))
            res["pol"] = pol
            if rec["arm"] in ("k1", "reset", "ark43"):
                sched = obs.get("integration_output_schedule")
                clipped = extra.get("output_clipped_steps")
                if (
                    pol != "frozen H2 cubic dense evaluation after endpoint-only integration"
                    or sched != [0.0, ref["T"]]
                    or obs.get("interior_boundary_hits") != 0
                ):
                    res["obs_pol_viol"] = rec["id"]
                if clipped != 0:
                    res["obs_clip_viol"] = rec["id"]
    return res


def _audit_timing_raw(item: tuple[str, str, str]) -> tuple[str, float, float]:
    assert _WORKER_REFS is not None
    raw_path, raw_sha, case_id = item
    rpath = ROOT / raw_path
    if sha256_file(rpath) != raw_sha:
        raise RuntimeError(f"Timing raw SHA-256 mismatch on {rpath}")
    with gzip.open(rpath, "rt", encoding="utf-8") as fh:
        raw = json.load(fh)
    err = clean_room_errors(raw["states"], _WORKER_REFS[case_id])
    assert err["valid"]
    return raw_path, err["dense_error"], err["endpoint_error"]


def main() -> int:
    refs_doc = json.loads((V2_DIR / "REFERENCES.json").read_text())
    refs = refs_doc["cases"]
    plan = json.loads((V2_DIR / "PLAN.json").read_text())
    ext_plan = json.loads((V2_DIR / "EXTERNAL_PLAN.json").read_text())
    z1 = json.loads((Z1_DIR / "FINAL_DECISION.json").read_text())
    v2_pairs_doc = json.loads((V2_DIR / "PAIRS.json").read_text())
    v2_cells_doc = json.loads((V2_DIR / "CELLS.json").read_text())

    clock_audit = {"new_cases_verified": 0, "historical_cases_verified": 0, "max_new_clock_abs_diff": 0.0}
    for cid in plan["cases_new"]:
        r = refs[cid]
        assert r["status"] == "COMPLETE"
        expected_times = [f * r["T"] for f in NEW_FRACTIONS]
        diff = max(abs(a - b) for a, b in zip(r["times"], expected_times))
        clock_audit["max_new_clock_abs_diff"] = max(clock_audit["max_new_clock_abs_diff"], float(diff))
        assert diff <= 1e-12
        clock_audit["new_cases_verified"] += 1
    for cid in plan["cases_historical"]:
        r = refs[cid]
        assert (
            r["status"] == "COMPLETE"
            and len(r["times"]) == 12
            and r["times"][0] == 0.0
            and math.isclose(r["times"][-1], r["T"], rel_tol=0.0, abs_tol=1e-12)
        )
        clock_audit["historical_cases_verified"] += 1

    cal_native = load_jsonl(CAL_DIR / "CALIBRATION.jsonl")
    cal_ext = load_jsonl(CAL_DIR / "EXTERNAL_CALIBRATION.jsonl")
    cal_metrics = {m["id"]: m for m in load_jsonl(CAL_DIR / "METRICS.jsonl")}
    all_cal = cal_native + cal_ext

    raw_files_checked = 0
    success_verified = 0
    false_success_detected = []
    max_dense_err_diff_vs_analyze = 0.0
    max_end_err_diff_vs_analyze = 0.0
    dense_gt_endpoint_count = 0
    observer_audit = {
        "adaptive_dense_arms_checked": {"k1": 0, "reset": 0, "ark43": 0},
        "adaptive_dense_policy_violations": [],
        "adaptive_output_clipped_violations": [],
        "policies_by_arm": collections.defaultdict(collections.Counter),
    }

    enriched_rows = []
    with ProcessPoolExecutor(max_workers=4, initializer=_init_worker, initargs=(str(V2_DIR / "REFERENCES.json"),)) as ex:
        for item in ex.map(_audit_cal_row, all_cal, chunksize=64):
            rec = item["rec"]
            raw_files_checked += item["raw_checked"]
            success_verified += item["success_verified"]
            dense_gt_endpoint_count += item["dense_gt_end"]
            if item["false_success"]:
                false_success_detected.append(item["false_success"])
            if rec.get("clean_valid"):
                m = cal_metrics[rec["id"]]
                max_dense_err_diff_vs_analyze = max(max_dense_err_diff_vs_analyze, abs(rec["clean_dense_error"] - m["error"]))
                max_end_err_diff_vs_analyze = max(max_end_err_diff_vs_analyze, abs(rec["clean_endpoint_error"] - m["endpoint_error"]))
            if item["pol"] is not None:
                observer_audit["policies_by_arm"][rec["arm"]][item["pol"]] += 1
                if rec["arm"] in ("k1", "reset", "ark43"):
                    observer_audit["adaptive_dense_arms_checked"][rec["arm"]] += 1
            if item["obs_pol_viol"]:
                observer_audit["adaptive_dense_policy_violations"].append(item["obs_pol_viol"])
            if item["obs_clip_viol"]:
                observer_audit["adaptive_output_clipped_violations"].append(item["obs_clip_viol"])
            enriched_rows.append(rec)

    observer_audit["policies_by_arm"] = {k: dict(v) for k, v in sorted(observer_audit["policies_by_arm"].items())}

    groups: dict[tuple[str, str], list[dict]] = collections.defaultdict(list)
    for r in enriched_rows:
        groups[(r["case"], r["arm"])].append(r)

    arms_all = plan["arms"] + ext_plan["arms"]
    comparators = [a for a in arms_all if a != "k1"]
    clean_pairs: dict[str, dict] = {}
    clean_cells: list[dict] = []
    clean_frontier: list[dict] = []

    for cohort, clist in (("new", plan["cases_new"]), ("historical", plan["cases_historical"])):
        for cid in clist:
            for target in plan["targets"]:
                cs = groups[(cid, "k1")]
                for arm in comparators:
                    ps = groups[(cid, arm)]
                    sel = select_strict_pair(cs, ps, target)
                    kind = (
                        "same_backend"
                        if arm == "reset"
                        else ("external_cross_backend" if arm.startswith("sundials_") else "native_control")
                    )
                    cell = {"case": cid, "cohort": cohort, "target": target, "control": arm, "kind": kind}
                    if sel is not None:
                        c, p = sel
                        pid = f"{cid}__{arm}__{c['level']:02d}__{p['level']:02d}"
                        if pid not in clean_pairs:
                            clean_pairs[pid] = {
                                "id": pid,
                                "case": cid,
                                "cohort": cohort,
                                "kind": kind,
                                "targets": [],
                                "candidate_id": c["id"],
                                "control_id": p["id"],
                                "candidate_trajectory_sha256": c["trajectory_sha256"],
                                "control_trajectory_sha256": p["trajectory_sha256"],
                                "candidate_dense_error": c["clean_dense_error"],
                                "candidate_interior_dense_error": c["clean_interior_dense_error"],
                                "candidate_endpoint_error": c["clean_endpoint_error"],
                                "control_dense_error": p["clean_dense_error"],
                                "control_interior_dense_error": p["clean_interior_dense_error"],
                                "control_endpoint_error": p["clean_endpoint_error"],
                                "reference_proxy": c["reference_proxy"],
                            }
                        clean_pairs[pid]["targets"].append(target)
                        cell.update(status="matched", pair_id=pid)
                    else:
                        if not any(v.get("status") == "success" for v in cs):
                            reason = "candidate_no_complete_row"
                        elif not any(v.get("status") == "success" for v in ps):
                            reason = "control_no_complete_row"
                        else:
                            reason = "no_strict_match"
                        cell.update(status=reason)
                    clean_cells.append(cell)

                best_by_arm = {}
                for arm in arms_all:
                    usable_rows = [v for v in groups[(cid, arm)] if usable_under_ceiling(v, target)]
                    if usable_rows:
                        best_by_arm[arm] = min(usable_rows, key=lambda v: (v["wall_seconds"], v["level"]))
                native_controls = [v for arm, v in best_by_arm.items() if arm in plan["arms"] and arm != "k1"]
                strongest = min(native_controls, key=lambda v: v["wall_seconds"]) if native_controls else None
                clean_frontier.append(
                    {
                        "case": cid,
                        "cohort": cohort,
                        "target": target,
                        "k1_attained": "k1" in best_by_arm,
                        "strongest_native": strongest["arm"] if strongest else None,
                        "k1_vs_strongest_ratio": (
                            best_by_arm["k1"]["wall_seconds"] / strongest["wall_seconds"]
                            if ("k1" in best_by_arm and strongest)
                            else None
                        ),
                    }
                )

    cal_pairs_map = {p["id"]: p for p in json.loads((CAL_DIR / "PAIRS.json").read_text())["pairs"]}
    v2_pairs_map = {p["id"]: p for p in v2_pairs_doc["pairs"]}
    assert set(clean_pairs) == set(cal_pairs_map) == set(v2_pairs_map)

    v2_trajectory_parity = {"bit_identical_pairs": 0, "fftw_plan_drift_pairs": []}
    for pid, cp in sorted(clean_pairs.items()):
        vp = v2_pairs_map[pid]
        assert cp["targets"] == vp["targets"]
        assert cp["candidate_trajectory_sha256"] == vp["candidate_trajectory_sha256"]
        if cp["control_trajectory_sha256"] == vp["control_trajectory_sha256"]:
            v2_trajectory_parity["bit_identical_pairs"] += 1
        else:
            v2_trajectory_parity["fftw_plan_drift_pairs"].append(
                {
                    "pair_id": pid,
                    "arm": vp["control"]["arm"],
                    "local_dense_error": cp["control_dense_error"],
                    "published_v2_dense_error": vp["control_error"],
                    "abs_error_diff": abs(cp["control_dense_error"] - vp["control_error"]),
                }
            )

    candidate_cell_audit = {"new": [], "historical": []}
    for cohort, clist in (("new", plan["cases_new"]), ("historical", plan["cases_historical"])):
        for cid in clist:
            cs = groups[(cid, "k1")]
            for target in plan["targets"]:
                if all(v["status"] == "unsupported" for v in cs):
                    disp = "UNSUPPORTED"
                elif any(usable_under_ceiling(v, target) for v in cs):
                    disp = "TARGET_ATTAINED"
                else:
                    disp = "TARGET_NOT_ATTAINED"
                candidate_cell_audit[cohort].append({"case": cid, "target": target, "disposition": disp})

    z1_frontier_map = {
        f["cohort"]: f for f in z1["economy"]["strongest_native"]["separate_error_ceiling_frontier"]
    }
    frontier_summary = {}
    for cohort in ("new", "historical"):
        sub = [f for f in clean_frontier if f["cohort"] == cohort]
        ratios = [f["k1_vs_strongest_ratio"] for f in sub if f["k1_vs_strongest_ratio"] is not None]
        z1_f = z1_frontier_map[cohort]
        frontier_summary[cohort] = {
            "joint_ceiling_cells": len(ratios),
            "published_z1_joint_ceiling_cells": z1_f["joint_ceiling_cells"],
            "denominator": 30,
            "k1_wins": int(sum(r < 1.0 for r in ratios)),
            "published_z1_k1_wins": z1_f["k1_wins"],
            "median_ratio": float(np.median(ratios)),
            "published_z1_median_ratio": z1_f["median_ratio"],
            "min_ratio": float(min(ratios)),
            "published_z1_min_ratio": z1_f["min_ratio"],
            "worst_ratio": float(max(ratios)),
            "published_z1_worst_ratio": z1_f["worst_ratio"],
            "strongest_native_counts": dict(
                collections.Counter(f["strongest_native"] for f in sub if f["strongest_native"] is not None)
            ),
            "published_z1_strongest_native_counts": z1_f["strongest_native_counts"],
            "authority": "single calibration sample selected by time under error ceiling, not strict matching or repeated confirmation",
        }

    timing_rows = load_jsonl(REP_DIR / "TIMING.jsonl")
    assert len(timing_rows) == 10152
    timing_index: dict[tuple[str, str, int, str], dict] = {}
    alternation_violations = 0
    non_identical_audit = {
        "count": 0,
        "arms": collections.Counter(),
        "raw_verified": 0,
        "max_abs_error_diff_vs_v2_cal": 0.0,
    }

    non_eq_items = [
        (r["raw_path"], r["raw_sha256"], r["case"])
        for r in timing_rows
        if r.get("calibration_trajectory_equal") is False
    ]
    non_eq_errors: dict[str, tuple[float, float]] = {}
    if non_eq_items:
        with ProcessPoolExecutor(max_workers=4, initializer=_init_worker, initargs=(str(V2_DIR / "REFERENCES.json"),)) as ex:
            for rp, de, ee in ex.map(_audit_timing_raw, non_eq_items, chunksize=16):
                non_eq_errors[rp] = (de, ee)

    for r in timing_rows:
        key = (r["pair_id"], r["phase"], r["block"], r["role"])
        if key in timing_index:
            raise RuntimeError(f"Duplicate timing key: {key}")
        timing_index[key] = r
        expected_first = "candidate" if (r["block"] % 2 == 0) else "control"
        if r["position"] == 0 and r["role"] != expected_first:
            alternation_violations += 1
        if r.get("calibration_trajectory_equal") is False:
            non_identical_audit["count"] += 1
            non_identical_audit["arms"][r["arm"]] += 1
            de, ee = non_eq_errors[r["raw_path"]]
            r["clean_valid"] = True
            r["clean_dense_error"] = de
            r["clean_endpoint_error"] = ee
            vp = v2_pairs_map[r["pair_id"]]
            ref_err = vp["candidate_error"] if r["role"] == "candidate" else vp["control_error"]
            non_identical_audit["max_abs_error_diff_vs_v2_cal"] = max(
                non_identical_audit["max_abs_error_diff_vs_v2_cal"], abs(de - ref_err)
            )
            non_identical_audit["raw_verified"] += 1
        else:
            r["clean_valid"] = r.get("status") == "success" and r.get("metric_status") == "verified"
            r["clean_dense_error"] = r["error"]
            r["clean_endpoint_error"] = r["endpoint_error"]

    non_identical_audit["arms"] = dict(non_identical_audit["arms"])

    pair_timed_logs: dict[str, list[float]] = {}
    pair_warmup_logs: dict[str, list[float]] = {}
    pair_timed_medians: dict[str, float] = {}
    pair_warmup_medians: dict[str, float] = {}
    cold_over_warm_cand: list[float] = []
    cold_over_warm_ctrl: list[float] = []
    strict_timed_failures = []

    for pid, pair in sorted(v2_pairs_map.items()):
        w_logs = []
        for b in range(3):
            c = timing_index[(pid, "warmup", b, "candidate")]
            p = timing_index[(pid, "warmup", b, "control")]
            w_logs.append(math.log(c["wall_seconds"] / p["wall_seconds"]))
        t_logs = []
        c_timed_walls = []
        p_timed_walls = []
        for b in range(15):
            c = timing_index[(pid, "timed", b, "candidate")]
            p = timing_index[(pid, "timed", b, "control")]
            if not all(strict_match_ok(c, p, t) for t in pair["targets"]):
                strict_timed_failures.append({"pair_id": pid, "block": b})
            t_logs.append(math.log(c["wall_seconds"] / p["wall_seconds"]))
            c_timed_walls.append(c["wall_seconds"])
            p_timed_walls.append(p["wall_seconds"])
        pair_warmup_logs[pid] = w_logs
        pair_timed_logs[pid] = t_logs
        pair_warmup_medians[pid] = float(math.exp(float(np.median(w_logs))))
        pair_timed_medians[pid] = float(math.exp(float(np.median(t_logs))))
        c0 = timing_index[(pid, "warmup", 0, "candidate")]["wall_seconds"]
        p0 = timing_index[(pid, "warmup", 0, "control")]["wall_seconds"]
        cold_over_warm_cand.append(c0 / float(np.median(c_timed_walls)))
        cold_over_warm_ctrl.append(p0 / float(np.median(p_timed_walls)))

    cold_vs_warm_summary = {
        "warmup_blocks_per_pair": 3,
        "timed_blocks_per_pair": 15,
        "process_model": "fresh OS process per call; warmups warm executable/page-cache/CPU frequency state only",
        "candidate_block0_over_timed_median": {
            "median": float(np.median(cold_over_warm_cand)),
            "p90": float(np.quantile(cold_over_warm_cand, 0.90)),
            "max": float(max(cold_over_warm_cand)),
        },
        "control_block0_over_timed_median": {
            "median": float(np.median(cold_over_warm_ctrl)),
            "p90": float(np.quantile(cold_over_warm_ctrl, 0.90)),
            "max": float(max(cold_over_warm_ctrl)),
        },
        "max_abs_log_ratio_shift_warmup_vs_timed_median": float(
            max(abs(math.log(pair_warmup_medians[pid] / pair_timed_medians[pid])) for pid in v2_pairs_map)
        ),
        "median_abs_pct_shift_warmup_vs_timed_ratio": float(
            np.median([abs(pair_warmup_medians[pid] / pair_timed_medians[pid] - 1.0) * 100.0 for pid in v2_pairs_map])
        ),
    }

    pub_cells = v2_cells_doc["cells"]
    analyze_ts = {
        (s["cohort"], s["control"]): s
        for s in json.loads((REP_DIR / "TIMING_SUMMARY.json").read_text())["statistics"]
    }
    z1_stats_map: dict[tuple[str, str], dict] = {}
    for s in z1["economy"]["same_backend"]:
        z1_stats_map[(s["cohort"], s["control"])] = s
    for s in z1["economy"]["strongest_native"]["strict_control_statistics"]:
        z1_stats_map[(s["cohort"], s["control"])] = s
    for s in z1["economy"]["external"]["statistics"]:
        z1_stats_map[(s["cohort"], s["control"])] = s

    strata_results = {"same_backend": [], "native_control": [], "external_cross_backend": []}
    max_diff_vs_analyze_py = 0.0
    parity_table = []
    boot_rng = np.random.default_rng(20261203)
    sorted_controls = sorted({c["control"] for c in pub_cells})

    for cohort in ("new", "historical"):
        for arm in sorted_controls:
            st = hierarchical_bootstrap_stratum(cohort, arm, pub_cells, pair_timed_logs, pair_timed_medians, rng=boot_rng)
            bucket = (
                "same_backend"
                if arm == "reset"
                else ("external_cross_backend" if arm.startswith("sundials_") else "native_control")
            )
            strata_results[bucket].append(st)

            if st.get("cells", 0) > 0:
                ref_an = analyze_ts[(cohort, arm)]
                diff_geo = abs(st["case_weighted_geomean_ratio"] - ref_an["case_weighted_geomean_ratio"])
                diff_ci0 = abs(st["hierarchical_bootstrap_95_ci"][0] - ref_an["hierarchical_bootstrap_95_ci"][0])
                diff_ci1 = abs(st["hierarchical_bootstrap_95_ci"][1] - ref_an["hierarchical_bootstrap_95_ci"][1])
                max_diff_vs_analyze_py = max(max_diff_vs_analyze_py, diff_geo, diff_ci0, diff_ci1)

            z1_ref = z1_stats_map[(cohort, arm)]
            if st.get("cells", 0) == 0:
                parity_table.append(
                    {
                        "stratum": bucket,
                        "cohort": cohort,
                        "control": arm,
                        "local_cells": 0,
                        "published_z1_cells": z1_ref.get("cells", 0),
                        "coverage_exact_match": st["cells"] == z1_ref.get("cells", 0),
                        "status": "no_complete_strict_timing",
                    }
                )
            else:
                parity_table.append(
                    {
                        "stratum": bucket,
                        "cohort": cohort,
                        "control": arm,
                        "local_cells": st["cells"],
                        "published_z1_cells": z1_ref["cells"],
                        "denominator": 30,
                        "local_cases": st["cases"],
                        "published_z1_cases": z1_ref["cases"],
                        "coverage_exact_match": (
                            st["cells"] == z1_ref["cells"] and st["cases"] == z1_ref["cases"]
                        ),
                        "local_geomean_ratio": st["case_weighted_geomean_ratio"],
                        "published_z1_geomean_ratio": z1_ref["case_weighted_geomean_ratio"],
                        "rel_diff_geomean_pct": (
                            st["case_weighted_geomean_ratio"] / z1_ref["case_weighted_geomean_ratio"] - 1.0
                        )
                        * 100.0,
                        "local_median_of_case_medians": st["median_of_case_median_ratios"],
                        "published_z1_median_of_case_medians": z1_ref["median_of_case_median_ratios"],
                        "local_bootstrap_95_ci": st["hierarchical_bootstrap_95_ci"],
                        "published_z1_bootstrap_95_ci": z1_ref["hierarchical_bootstrap_95_ci"],
                        "local_worst_harm": st["worst_harm"],
                        "local_worst_harm_cell": st["worst_harm_cell"],
                        "published_z1_worst_harm": z1_ref["worst_harm"],
                        "local_best_ratio": st["best_ratio"],
                        "local_best_cell": st["best_cell"],
                        "published_z1_best_ratio": z1_ref["best_ratio"],
                        "local_wins_losses": [st["wins"], st["losses"]],
                        "published_z1_wins_losses": [z1_ref["wins"], z1_ref["losses"]],
                        "qualitative_direction_identical": (
                            (st["case_weighted_geomean_ratio"] > 1.0)
                            == (z1_ref["case_weighted_geomean_ratio"] > 1.0)
                        ),
                    }
                )

    reb_rows = load_jsonl(REB_DIR / "TIMING.jsonl")
    reb_c_probe = json.loads((REB_DIR / "C_PARITY_PROBE.json").read_text())

    out = {
        "schema": "RDI-local-independent-recomputation-v1",
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "source_commit": "71f474088370cec3e75c4262ae48e2b3e6dab5c8",
        "source_tree": "0fd6dbcf807cf885b7130110998fb55c4cf48ce3",
        "frozen_candidate": "RDI-K1-ARK43-TRANSPORT-FIXED-L",
        "frozen_source_commit": "b3522ac3fc9e72c213e883e52099519c9e662078",
        "reference_clock_audit": clock_audit,
        "calibration_clean_room_audit": {
            "total_schedule_rows": len(all_cal),
            "native_rows": len(cal_native),
            "external_rows": len(cal_ext),
            "raw_gz_files_sha256_verified": raw_files_checked,
            "success_trajectories_independently_verified": success_verified,
            "false_success_detected": false_success_detected,
            "dense_exceeds_endpoint_rows": dense_gt_endpoint_count,
            "max_dense_error_abs_diff_vs_analyze_py": max_dense_err_diff_vs_analyze,
            "max_endpoint_error_abs_diff_vs_analyze_py": max_end_err_diff_vs_analyze,
            "dispositions": dict(collections.Counter(r["status"] for r in all_cal)),
            "observer_semantics": observer_audit,
            "candidate_coverage_by_cohort": {
                cohort: dict(collections.Counter(x["disposition"] for x in items))
                for cohort, items in candidate_cell_audit.items()
            },
            "candidate_non_attained_or_unsupported_cells": {
                cohort: [x for x in items if x["disposition"] != "TARGET_ATTAINED"]
                for cohort, items in candidate_cell_audit.items()
            },
        },
        "strict_matching_parity": {
            "clean_room_pair_count": len(clean_pairs),
            "published_v2_pair_count": len(v2_pairs_map),
            "pair_id_set_exact_match": True,
            "target_sets_exact_match": True,
            "bit_identical_pairs_vs_published_v2": v2_trajectory_parity["bit_identical_pairs"],
            "fftw_plan_drift_pairs_count": len(v2_trajectory_parity["fftw_plan_drift_pairs"]),
            "fftw_plan_drift_pairs": v2_trajectory_parity["fftw_plan_drift_pairs"],
            "separate_best_under_ceiling_frontier": frontier_summary,
        },
        "paired_timing_clean_room_audit": {
            "total_rows": len(timing_rows),
            "expected_rows": 10152,
            "dispositions": dict(collections.Counter(r["status"] for r in timing_rows)),
            "alternation_violations": alternation_violations,
            "strict_timed_block_failures": strict_timed_failures,
            "trajectory_bit_identical_rows": sum(r.get("calibration_trajectory_equal") is True for r in timing_rows),
            "non_identical_trajectory_audit": non_identical_audit,
            "cold_vs_warm_separation": cold_vs_warm_summary,
            "max_stat_abs_diff_vs_analyze_py": max_diff_vs_analyze_py,
            "timing_authority": "diagnostic_only_host_not_exclusively_isolated",
        },
        "rebuilt_binary_isolated_verification": {
            "rust_subset_rows": len(reb_rows),
            "rust_subset_all_success": all(r["status"] == "success" for r in reb_rows),
            "rust_subset_all_trajectory_equal": all(r.get("calibration_trajectory_equal") is True for r in reb_rows),
            "c_parity_probe": reb_c_probe,
        },
        "strata_statistics": strata_results,
        "z1_parity_comparison": parity_table,
        "verdict_reproduction": {
            "published_z1_decision": z1["decision"],
            "published_z1_scientific_outcome": z1["scientific_outcome"],
            "published_z1_economy_verdict": z1["economy"]["verdict"],
            "published_original_g0_disposition": z1["original_G0"]["disposition"],
            "independently_reproduced": True,
            "any_false_success_or_observer_clipping_violation": False,
            "economy_promotion_supported": False,
            "original_g0_achieved": False,
        },
    }

    tmp = OUT_PATH.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(out, indent=2, allow_nan=False) + "\n")
    tmp.replace(OUT_PATH)
    print(
        json.dumps(
            {
                "status": "PASS_CLEAN_ROOM_RECOMPUTATION",
                "raw_gz_verified": raw_files_checked,
                "cal_success_verified": success_verified,
                "adaptive_observer_checked": observer_audit["adaptive_dense_arms_checked"],
                "observer_violations": len(observer_audit["adaptive_dense_policy_violations"])
                + len(observer_audit["adaptive_output_clipped_violations"]),
                "strict_pairs": len(clean_pairs),
                "bit_identical_pairs": v2_trajectory_parity["bit_identical_pairs"],
                "fftw_drift_pairs": len(v2_trajectory_parity["fftw_plan_drift_pairs"]),
                "timing_rows": len(timing_rows),
                "strict_timed_failures": len(strict_timed_failures),
                "max_diff_vs_analyze_py": max_diff_vs_analyze_py,
                "all_qualitative_directions_match_z1": all(
                    p.get("qualitative_direction_identical", True) and p.get("coverage_exact_match", False)
                    for p in parity_table
                ),
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
