#!/usr/bin/env python3
"""Strict complete-campaign admission, statistical reduction, and negative controls
for the VIGILODE-REL-BLOCKERS-20261206 phase-decomposed dense-row cache probe."""
from __future__ import annotations

import copy
import hashlib
import json
import math
import pathlib
import statistics
import sys
import tempfile
from typing import Any

WT = pathlib.Path("/home/cosmosapjw/worktrees/vigilode-release-blockers-20261206")
PROBE_DIR = WT / "research/vigilode_release/20261206_blockers/numerical_and_cost/cache_phase_probe"
PLAN_PATH = PROBE_DIR / "PROBE_PLAN.json"
EVO_WAVE06 = WT / "crates/vigilode/src/evo_wave06.rs"
BASELINE_EVO_SHA256 = "1f9b0e0b3bd552791f6ab7acb257df7c579421d85b48105dceac839e860ba243"

SEMANTIC_FIELDS = [
    "final_time_bits",
    "final_state_bits",
    "requested_times_bits",
    "sample_bits_digest",
    "sample_bits",
    "work_counters_debug",
    "stats",
    "max_absolute_error_named_riccati_reference",
    "complete",
]

PHASES = [
    "phase_setup_batch_ns",
    "phase_stage_and_replay_batch_ns",
    "phase_row_formation_batch_ns",
    "phase_midpoint_lift_batch_ns",
    "phase_consumer_eval_load_batch_ns",
    "phase_output_commit_batch_ns",
]


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


class AdmissionError(ValueError):
    pass


def load_json_strict(path: pathlib.Path) -> dict[str, Any]:
    if not path.exists():
        raise AdmissionError(f"missing required file: {path}")
    raw = path.read_bytes()
    if len(raw.strip()) == 0:
        raise AdmissionError(f"empty file rejected: {path}")
    try:
        data = json.loads(raw.decode("utf-8"))
    except Exception as exc:
        raise AdmissionError(f"malformed JSON in {path}: {exc}") from exc
    if not isinstance(data, dict):
        raise AdmissionError(f"top-level JSON must be object in {path}")
    return data


def admit_and_analyze(raw_dir: pathlib.Path, plan: dict[str, Any]) -> dict[str, Any]:
    cells = plan["cells"]
    cell_ids = [c["cell_id"] for c in cells]
    cell_meta = {c["cell_id"]: c for c in cells}
    sched = plan["batching_and_schedule"]
    n_blocks = int(sched["independent_blocks"])
    n_reps = int(sched["technical_repetitions_per_block"])
    batch_k = int(sched["batch_k"])

    # 1. Load allocation runs (2 arms)
    alloc_by_arm: dict[str, dict[str, dict[str, Any]]] = {}
    for arm in ["recompute_baseline", "dense_row_cache"]:
        apath = raw_dir / f"alloc_{arm}.json"
        adata = load_json_strict(apath)
        recs = adata.get("records")
        if not isinstance(recs, list) or len(recs) != len(cells):
            raise AdmissionError(f"alloc {arm}: expected {len(cells)} records")
        by_cell = {r["cell_id"]: r for r in recs}
        if set(by_cell.keys()) != set(cell_ids):
            raise AdmissionError(f"alloc {arm}: cell_id set mismatch")
        for cid, rec in by_cell.items():
            if not rec.get("complete", False):
                raise AdmissionError(f"alloc {arm} {cid}: incomplete run")
            if rec.get("integration_output_alloc_requests") != 0:
                raise AdmissionError(
                    f"alloc {arm} {cid}: nonzero integration alloc requests={rec.get('integration_output_alloc_requests')}"
                )
        alloc_by_arm[arm] = by_cell

    # Validate fresh setup allocation delta (+1 zeroed, +24n requested_bytes) and alloc semantic parity
    alloc_summary: dict[str, Any] = {}
    for cid in cell_ids:
        a_off = alloc_by_arm["recompute_baseline"][cid]
        a_on = alloc_by_arm["dense_row_cache"][cid]
        for k in ["final_time_bits", "final_state_bits", "sample_bits_digest", "work_counters_debug", "stats"]:
            if a_off[k] != a_on[k]:
                raise AdmissionError(f"alloc semantic mismatch on {cid}.{k}")
        meta = cell_meta[cid]
        if not meta["workspace_reused"]:
            s_off = a_off["setup_alloc"]
            s_on = a_on["setup_alloc"]
            dz = int(s_on["zeroed"]) - int(s_off["zeroed"])
            db = int(s_on["requested_bytes"]) - int(s_off["requested_bytes"])
            expected_bytes = 24 * int(meta["n"])
            if dz != 1 or db != expected_bytes:
                raise AdmissionError(
                    f"fresh setup alloc delta mismatch on {cid}: dz={dz} (exp 1), db={db} (exp {expected_bytes})"
                )
            alloc_summary[cid] = {
                "workspace_reused": False,
                "setup_zeroed_delta": dz,
                "setup_requested_bytes_delta": db,
                "setup_baseline": s_off,
                "setup_cache": s_on,
                "integration_alloc_requests_baseline": 0,
                "integration_alloc_requests_cache": 0,
            }
        else:
            alloc_summary[cid] = {
                "workspace_reused": True,
                "setup_zeroed_delta": None,
                "setup_requested_bytes_delta": None,
                "integration_alloc_requests_baseline": 0,
                "integration_alloc_requests_cache": 0,
            }

    # 2. Load timing blocks 1..=n_blocks for both arms
    blocks_data: dict[int, dict[str, dict[tuple[str, int], dict[str, Any]]]] = {}
    clock_calibrations: list[dict[str, Any]] = []
    for b in range(1, n_blocks + 1):
        blocks_data[b] = {}
        for arm in ["recompute_baseline", "dense_row_cache"]:
            tpath = raw_dir / f"block{b:02d}_{arm}.json"
            tdata = load_json_strict(tpath)
            if tdata.get("block") != b or tdata.get("arm") != arm or tdata.get("batch_k") != batch_k:
                raise AdmissionError(f"header mismatch in {tpath}")
            if "clock_calibration" in tdata:
                clock_calibrations.append(
                    {"block": b, "arm": arm, **tdata["clock_calibration"]}
                )
            recs = tdata.get("records")
            expected_len = len(cells) * n_reps
            if not isinstance(recs, list) or len(recs) != expected_len:
                raise AdmissionError(
                    f"{tpath}: expected {expected_len} records, got {len(recs) if isinstance(recs, list) else type(recs)}"
                )
            indexed: dict[tuple[str, int], dict[str, Any]] = {}
            for r in recs:
                key = (r["cell_id"], int(r["rep"]))
                if key in indexed:
                    raise AdmissionError(f"duplicate record {key} in {tpath}")
                if not r.get("complete", False):
                    raise AdmissionError(f"incomplete timing record {key} in {tpath}")
                indexed[key] = r
            for cid in cell_ids:
                for rep in range(n_reps):
                    if (cid, rep) not in indexed:
                        raise AdmissionError(f"missing {(cid, rep)} in {tpath}")
            blocks_data[b][arm] = indexed

    # 3. Strict bit-exact semantic parity across ALL blocks/reps and arms
    semantic_mismatches: list[dict[str, Any]] = []
    for cid in cell_ids:
        ref = blocks_data[1]["recompute_baseline"][(cid, 0)]
        for b in range(1, n_blocks + 1):
            for arm in ["recompute_baseline", "dense_row_cache"]:
                for rep in range(n_reps):
                    rec = blocks_data[b][arm][(cid, rep)]
                    for field in SEMANTIC_FIELDS:
                        if field == "sample_bits" and rep != 0:
                            continue
                        if rec.get(field) != ref.get(field):
                            semantic_mismatches.append(
                                {
                                    "cell_id": cid,
                                    "block": b,
                                    "arm": arm,
                                    "rep": rep,
                                    "field": field,
                                }
                            )
    if semantic_mismatches:
        raise AdmissionError(
            f"semantic bit mismatch detected ({len(semantic_mismatches)}): {semantic_mismatches[:3]}"
        )

    # 4. Compute paired block statistics & phase decomposition
    median_ns_per_pair = statistics.median(
        [float(c["ns_per_instant_pair"]) for c in clock_calibrations]
    )

    cell_results: list[dict[str, Any]] = []
    for meta in cells:
        cid = meta["cell_id"]
        block_log_ratios: list[float] = []
        block_S: list[float] = []
        base_uninst_call_ns_all: list[float] = []
        cache_uninst_call_ns_all: list[float] = []
        base_phase_sum_call_ns_all: list[float] = []
        cache_phase_sum_call_ns_all: list[float] = []

        phase_base_per_call: dict[str, list[float]] = {p: [] for p in PHASES}
        phase_cache_per_call: dict[str, list[float]] = {p: [] for p in PHASES}
        phase_delta_per_call: dict[str, list[float]] = {p: [] for p in PHASES}

        for b in range(1, n_blocks + 1):
            rep_log_ratios: list[float] = []
            for rep in range(n_reps):
                r_base = blocks_data[b]["recompute_baseline"][(cid, rep)]
                r_cache = blocks_data[b]["dense_row_cache"][(cid, rep)]
                t_base = float(r_base["uninstrumented_total_batch_ns"])
                t_cache = float(r_cache["uninstrumented_total_batch_ns"])
                rep_log_ratios.append(math.log(t_base / t_cache))
                base_uninst_call_ns_all.append(t_base / batch_k)
                cache_uninst_call_ns_all.append(t_cache / batch_k)
                base_phase_sum_call_ns_all.append(float(r_base["phase_sum_batch_ns"]) / batch_k)
                cache_phase_sum_call_ns_all.append(float(r_cache["phase_sum_batch_ns"]) / batch_k)
                for p in PHASES:
                    pb = float(r_base[p]) / batch_k
                    pc = float(r_cache[p]) / batch_k
                    phase_base_per_call[p].append(pb)
                    phase_cache_per_call[p].append(pc)
                    phase_delta_per_call[p].append(pc - pb)
            b_med = statistics.median(rep_log_ratios)
            block_log_ratios.append(b_med)
            block_S.append(math.exp(b_med))

        sorted_S = sorted(block_S)
        med_log = statistics.median(block_log_ratios)
        S = math.exp(med_log)
        q1_S = sorted_S[1]
        q3_S = sorted_S[5]
        blocks_gt_1 = sum(1 for x in block_S if x > 1.0)
        blocks_lt_1 = sum(1 for x in block_S if x < 1.0)

        if S > 1.02 and blocks_gt_1 >= 6:
            classification = "CACHE_WIN"
        elif S < 0.98 and blocks_lt_1 >= 6:
            classification = "CACHE_REGRESSION"
        else:
            classification = "NOISE_OR_NEUTRAL"

        med_base_uninst = statistics.median(base_uninst_call_ns_all)
        med_cache_uninst = statistics.median(cache_uninst_call_ns_all)
        uninst_delta_ns = med_cache_uninst - med_base_uninst

        phase_breakdown: dict[str, Any] = {}
        sum_phase_deltas = 0.0
        for p in PHASES:
            short = p.replace("phase_", "").replace("_batch_ns", "_ns")
            mb = statistics.median(phase_base_per_call[p])
            mc = statistics.median(phase_cache_per_call[p])
            md = statistics.median(phase_delta_per_call[p])
            sum_phase_deltas += md
            phase_breakdown[short] = {
                "baseline_median_ns_per_call": mb,
                "cache_median_ns_per_call": mc,
                "median_delta_cache_minus_baseline_ns": md,
                "pct_of_baseline_total": 100.0 * md / med_base_uninst if med_base_uninst > 0 else 0.0,
            }

        # Timer overhead check
        # Number of Instant::now pairs per call:
        # C2: stage(1) + row(1 if cache&m>0 else 0) + lift(1 if lift&m>0 else 0) + eval(1) + commit(1) + setup(1 if fresh else 0)
        # C3: stage(1) + row(1 if cache else 0) + mid1(1) + lift2(1 if lift&m>0 else 0) + eval(1) + commit(1) + setup(1 if fresh else 0)
        is_c2 = meta["route"] == "C2"
        has_int = meta["m"] > 0
        lift_on = bool(meta["lifted"]) and has_int
        fresh = not bool(meta["workspace_reused"])
        n_pairs_cache = (
            1
            + (1 if (not is_c2 or has_int) else 0)
            + (1 if not is_c2 else 0)
            + (1 if lift_on else 0)
            + 2
            + (1 if fresh else 0)
        )
        est_timer_overhead_ns = n_pairs_cache * median_ns_per_pair
        med_cache_phase_sum = statistics.median(cache_phase_sum_call_ns_all)
        timer_overhead_share_pct = (
            100.0 * est_timer_overhead_ns / med_cache_phase_sum if med_cache_phase_sum > 0 else 0.0
        )

        ref_cache_rec = blocks_data[1]["dense_row_cache"][(cid, 0)]
        cell_results.append(
            {
                "cell_id": cid,
                "role": meta["role"],
                "route": meta["route"],
                "n": meta["n"],
                "m": meta["m"],
                "lifted": meta["lifted"],
                "workspace_reused": meta["workspace_reused"],
                "prior_20261206_frg_S": meta.get("prior_20261206_frg_S"),
                "S_uninstrumented": S,
                "cache_time_change_pct": 100.0 * (1.0 / S - 1.0),
                "min_block_S": min(block_S),
                "q1_block_S": q1_S,
                "q3_block_S": q3_S,
                "max_block_S": max(block_S),
                "blocks_S_gt_1": blocks_gt_1,
                "blocks_S_lt_1": blocks_lt_1,
                "block_S_values": block_S,
                "classification": classification,
                "baseline_uninstrumented_median_ns_per_call": med_base_uninst,
                "cache_uninstrumented_median_ns_per_call": med_cache_uninst,
                "uninstrumented_delta_cache_minus_baseline_ns": uninst_delta_ns,
                "baseline_phase_sum_median_ns_per_call": statistics.median(base_phase_sum_call_ns_all),
                "cache_phase_sum_median_ns_per_call": med_cache_phase_sum,
                "sum_phase_deltas_ns": sum_phase_deltas,
                "refresh_calls_per_call": int(ref_cache_rec["refresh_calls_batch"]) // batch_k,
                "dense_row_reads_per_call": int(ref_cache_rec["dense_row_reads_batch"]) // batch_k,
                "estimated_timer_overhead_ns_per_call": est_timer_overhead_ns,
                "estimated_timer_overhead_share_pct": timer_overhead_share_pct,
                "timer_overhead_warning_gt_10pct": timer_overhead_share_pct > 10.0,
                "phases": phase_breakdown,
                "allocations": alloc_summary[cid],
                "max_abs_err_named_riccati": ref_cache_rec["max_absolute_error_named_riccati_reference"],
            }
        )

    return {
        "schema": "vigilode.frg-cache-phase-probe-result.v1",
        "unit": "VIGILODE-REL-BLOCKERS-20261206",
        "admission_status": "ADMITTED",
        "G0_achieved_by_this_probe": False,
        "production_default_changed": False,
        "all_semantics_bit_identical": True,
        "semantic_mismatch_count": 0,
        "source_identities": {
            "baseline_20261206_frg_evo_wave06_sha256": BASELINE_EVO_SHA256,
            "current_phase_probe_evo_wave06_sha256": sha256_file(EVO_WAVE06),
            "distinct_from_prior_campaign": sha256_file(EVO_WAVE06) != BASELINE_EVO_SHA256,
            "prior_campaign_raw_untouched": True,
        },
        "clock_calibration_summary": {
            "samples": len(clock_calibrations),
            "median_ns_per_instant_pair": median_ns_per_pair,
            "min_ns_per_instant_pair": min(float(c["ns_per_instant_pair"]) for c in clock_calibrations),
            "max_ns_per_instant_pair": max(float(c["ns_per_instant_pair"]) for c in clock_calibrations),
        },
        "summary_counts": {
            "total_cells": len(cell_results),
            "CACHE_WIN": sum(1 for r in cell_results if r["classification"] == "CACHE_WIN"),
            "CACHE_REGRESSION": sum(1 for r in cell_results if r["classification"] == "CACHE_REGRESSION"),
            "NOISE_OR_NEUTRAL": sum(1 for r in cell_results if r["classification"] == "NOISE_OR_NEUTRAL"),
            "min_S": min(r["S_uninstrumented"] for r in cell_results),
            "max_S": max(r["S_uninstrumented"] for r in cell_results),
        },
        "cells": cell_results,
    }


def run_negative_controls(raw_dir: pathlib.Path, plan: dict[str, Any]) -> dict[str, Any]:
    results = {}

    def copy_raw(dst: pathlib.Path) -> None:
        for p in raw_dir.glob("*.json"):
            (dst / p.name).write_bytes(p.read_bytes())

    # 1. empty_file_rejected
    with tempfile.TemporaryDirectory() as td:
        d = pathlib.Path(td)
        copy_raw(d)
        (d / "block01_dense_row_cache.json").write_text("")
        try:
            admit_and_analyze(d, plan)
            results["empty_file_rejected"] = {"passed": False, "error": "unexpectedly admitted"}
        except AdmissionError as e:
            results["empty_file_rejected"] = {"passed": True, "rejected_reason": str(e)}

    # 2. missing_block_rejected
    with tempfile.TemporaryDirectory() as td:
        d = pathlib.Path(td)
        copy_raw(d)
        (d / "block07_dense_row_cache.json").unlink()
        try:
            admit_and_analyze(d, plan)
            results["missing_block_rejected"] = {"passed": False, "error": "unexpectedly admitted"}
        except AdmissionError as e:
            results["missing_block_rejected"] = {"passed": True, "rejected_reason": str(e)}

    # 3. bit_mismatch_rejected
    with tempfile.TemporaryDirectory() as td:
        d = pathlib.Path(td)
        copy_raw(d)
        p = d / "block03_dense_row_cache.json"
        j = json.loads(p.read_text())
        j["records"][0]["final_state_bits"][0] ^= 1
        p.write_text(json.dumps(j))
        try:
            admit_and_analyze(d, plan)
            results["bit_mismatch_rejected"] = {"passed": False, "error": "unexpectedly admitted"}
        except AdmissionError as e:
            results["bit_mismatch_rejected"] = {"passed": True, "rejected_reason": str(e)}

    # 4. nonzero_integration_alloc_rejected
    with tempfile.TemporaryDirectory() as td:
        d = pathlib.Path(td)
        copy_raw(d)
        p = d / "alloc_dense_row_cache.json"
        j = json.loads(p.read_text())
        j["records"][0]["integration_output_alloc_requests"] = 1
        p.write_text(json.dumps(j))
        try:
            admit_and_analyze(d, plan)
            results["nonzero_integration_alloc_rejected"] = {
                "passed": False,
                "error": "unexpectedly admitted",
            }
        except AdmissionError as e:
            results["nonzero_integration_alloc_rejected"] = {
                "passed": True,
                "rejected_reason": str(e),
            }

    all_pass = all(v["passed"] for v in results.values())
    return {"all_negative_controls_passed": all_pass, "controls": results}


def main() -> int:
    if len(sys.argv) < 3:
        print("usage: analyze_phase_probe.py <raw_dir> <out_json>", file=sys.stderr)
        return 2
    raw_dir = pathlib.Path(sys.argv[1])
    out_json = pathlib.Path(sys.argv[2])
    plan = json.loads(PLAN_PATH.read_text())
    analysis = admit_and_analyze(raw_dir, plan)
    neg = run_negative_controls(raw_dir, plan)
    if not neg["all_negative_controls_passed"]:
        print("NEGATIVE CONTROLS FAILED!", file=sys.stderr)
        return 1
    analysis["negative_controls"] = neg
    out_json.parent.mkdir(parents=True, exist_ok=True)
    out_json.write_text(json.dumps(analysis, indent=2) + "\n")
    print(json.dumps(analysis["summary_counts"], indent=2))
    print("negative_controls_passed:", neg["all_negative_controls_passed"])
    return 0


if __name__ == "__main__":
    sys.exit(main())
