#!/usr/bin/env python3
"""Deterministic verdict script for PREREG-RL-N11-MASS-FAST-DEFAULT-20261207 (G-MF-1..G-MF-10).

Reads frozen preregistration JSON + confirmatory run output JSONL and computes the verdict
without any post-hoc tuning. Evaluates G-MF-4 strictly per Q5 (timing_authority_registry
admissibility + quiet host + lower CI >= 1.15; otherwise INCONCLUSIVE, never PASS).
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import statistics
import sys
from pathlib import Path

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

ERR_RATIO_CAP = 1.25
ATTEMPTS_RATIO_CAP = 1.2
SPEEDUP_LCL_MIN = 1.15
ROUNDING_FLOOR = 1e-15


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def bootstrap_lcl_95(ratios: list[float], n_boot: int = 2000, seed: int = 20261207) -> float:
    import random

    rng = random.Random(seed)
    k = len(ratios)
    if k == 0:
        return 0.0
    if k == 1:
        return ratios[0]
    meds = []
    for _ in range(n_boot):
        sample = [ratios[rng.randrange(k)] for _ in range(k)]
        meds.append(statistics.median(sample))
    meds.sort()
    return meds[int(0.05 * len(meds))]


def evaluate(prereg_json: Path, runs_jsonl: Path, root: Path) -> dict:
    prereg = json.loads(prereg_json.read_text())
    rows = [json.loads(line) for line in runs_jsonl.read_text().splitlines() if line.strip()]

    # G-MF-10: script hash integrity
    expected_hashes = prereg["frozen_script_hashes"]
    hash_checks = {}
    g10_ok = prereg.get("status") == "FROZEN"
    for key, rel_and_sha in expected_hashes.items():
        p = root / rel_and_sha["path"]
        actual = sha256_file(p) if p.is_file() else "MISSING"
        ok = actual == rel_and_sha["sha256"]
        hash_checks[key] = {"path": rel_and_sha["path"], "expected": rel_and_sha["sha256"], "actual": actual, "ok": ok}
        g10_ok = g10_ok and ok

    # Partition rows by record kind
    cells = [r for r in rows if r.get("record") == "confirmatory_cell"]
    impasse_rows = [r for r in rows if r.get("record") == "impasse_cell"]
    alloc_rows = [r for r in rows if r.get("record") == "hotloop_alloc"]
    golden_rows = [r for r in rows if r.get("record") == "default_path_golden_shadow"]
    refusal_rows = [r for r in rows if r.get("record") == "refusal_parity"]
    mutation_rows = [r for r in rows if r.get("record") == "mutation_power"]
    ref_summary = next((r for r in rows if r.get("record") == "reference_dispute_summary"), None)
    timing_meta = next((r for r in rows if r.get("record") == "timing_authority_meta"), {})

    # G-MF-1: status parity both directions
    g1_mismatches = [
        {"case": c["case"], "rtol": c["rtol"], "seq_ok": c["seq_ok"], "fast_ok": c["fast_ok"]}
        for c in cells
        if bool(c["seq_ok"]) != bool(c["fast_ok"])
    ]
    g1_ok = len(cells) == prereg["corpus_summary"]["total_pre_fold_cells"] and len(g1_mismatches) == 0

    # G-MF-2: error ratio <= 1.25 on every cell where both succeed (with 1e-15 rounding floor)
    g2_violations = []
    max_err_ratio = 0.0
    for c in cells:
        if c["seq_ok"] and c["fast_ok"]:
            ratio = max(float(c["fast_err"]), ROUNDING_FLOOR) / max(float(c["seq_err"]), ROUNDING_FLOOR)
            max_err_ratio = max(max_err_ratio, ratio)
            if ratio > ERR_RATIO_CAP:
                g2_violations.append({"case": c["case"], "rtol": c["rtol"], "ratio": ratio, "seq_err": c["seq_err"], "fast_err": c["fast_err"]})
    g2_ok = g1_ok and len(g2_violations) == 0

    # G-MF-3: attempts ratio <= 1.2 on every cell
    g3_violations = []
    max_att_ratio = 0.0
    for c in cells:
        if c["seq_ok"] and c["fast_ok"]:
            ratio = float(c["fast_attempts"]) / max(1.0, float(c["seq_attempts"]))
            max_att_ratio = max(max_att_ratio, ratio)
            if ratio > ATTEMPTS_RATIO_CAP:
                g3_violations.append({"case": c["case"], "rtol": c["rtol"], "ratio": ratio})
    g3_ok = g1_ok and len(g3_violations) == 0

    # G-MF-4: cost (Q5: requires timing_authority_registry == Admissible AND quiet host AND LCL >= 1.15; else INCONCLUSIVE)
    speedups = [float(c["seq_wall_ms"]) / float(c["fast_wall_ms"]) for c in cells if c.get("fast_wall_ms", 0) > 0 and c.get("seq_wall_ms", 0) > 0]
    work_ratios = [float(c["seq_work_ir"]) / float(c["fast_work_ir"]) for c in cells if c.get("fast_work_ir", 0) > 0 and c.get("seq_work_ir", 0) > 0]
    med_speedup = statistics.median(speedups) if speedups else 0.0
    lcl_speedup = bootstrap_lcl_95(speedups) if speedups else 0.0
    med_work_ratio = statistics.median(work_ratios) if work_ratios else 0.0
    registry_status = timing_meta.get("compiled_timing_authority_status", "Hold")
    host_quiet = bool(timing_meta.get("host_quiet_admissible", False))
    if registry_status != "Admissible" or not host_quiet:
        g4_status = "INCONCLUSIVE"
    elif lcl_speedup >= SPEEDUP_LCL_MIN:
        g4_status = "PASS"
    else:
        g4_status = "FAIL"

    # G-MF-5: prewarmed hot loop 0 requests, 0 bytes (Q6 strict)
    g5_ok = bool(alloc_rows) and all(int(a["alloc_requests"]) == 0 and int(a["alloc_bytes"]) == 0 for a in alloc_rows)

    # G-MF-6: default_path_golden shadow check
    g6_ok = bool(golden_rows) and all(bool(g["ok"]) for g in golden_rows)

    # G-MF-7: refusal parity bit-identical with typed reason
    g7_ok = bool(refusal_rows) and all(bool(r["bit_identical_to_base"]) and bool(r["typed_reason_recorded"]) for r in refusal_rows)

    # G-MF-8: impasse points fail in both routes
    g8_ok = bool(impasse_rows) and all((not r["seq_ok"]) and (not r["fast_ok"]) for r in impasse_rows)

    # G-MF-9: power (both mutations break >= 1 confirmatory cell on G-MF-2; failure => INCONCLUSIVE per Sec. 5)
    mut_by_name = {m["mutation"]: m for m in mutation_rows}
    g9_ok = (
        "stage_mass_term_removed" in mut_by_name
        and "interior_mass_defect_removed" in mut_by_name
        and int(mut_by_name["stage_mass_term_removed"]["cells_failing_g_mf_2"]) >= 1
        and int(mut_by_name["interior_mass_defect_removed"]["cells_failing_g_mf_2"]) >= 1
    )
    g9_status = "PASS" if g9_ok else "INCONCLUSIVE"

    # Reference dispute rule (Sec. 5: dispute exceeding frozen rule => INCONCLUSIVE)
    ref_ok = bool(ref_summary) and bool(ref_summary.get("all_within_frozen_dispute_rule", False))
    ref_status = "PASS" if ref_ok else "INCONCLUSIVE"

    items = {
        "G-MF-1": {"status": "PASS" if g1_ok else "FAIL", "cells_checked": len(cells), "mismatches": g1_mismatches},
        "G-MF-2": {"status": "PASS" if g2_ok else "FAIL", "max_err_ratio": max_err_ratio, "cap": ERR_RATIO_CAP, "violations": g2_violations},
        "G-MF-3": {"status": "PASS" if g3_ok else "FAIL", "max_attempts_ratio": max_att_ratio, "cap": ATTEMPTS_RATIO_CAP, "violations": g3_violations},
        "G-MF-4": {
            "status": g4_status,
            "compiled_timing_authority_status": registry_status,
            "host_quiet_admissible": host_quiet,
            "diagnostic_median_wall_speedup": med_speedup,
            "diagnostic_lcl95_wall_speedup": lcl_speedup,
            "work_model_v2_median_ir_ratio": med_work_ratio,
            "required_lcl": SPEEDUP_LCL_MIN,
        },
        "G-MF-5": {"status": "PASS" if g5_ok else "FAIL", "records": alloc_rows},
        "G-MF-6": {"status": "PASS" if g6_ok else "FAIL", "records": golden_rows},
        "G-MF-7": {"status": "PASS" if g7_ok else "FAIL", "records": refusal_rows},
        "G-MF-8": {"status": "PASS" if g8_ok else "FAIL", "records": impasse_rows},
        "G-MF-9": {"status": g9_status, "records": mutation_rows},
        "G-MF-10": {"status": "PASS" if g10_ok else "FAIL", "hash_checks": hash_checks},
        "REF-DISPUTE": {"status": ref_status, "summary": ref_summary},
    }

    statuses = [v["status"] for v in items.values()]
    if any(s == "FAIL" for s in statuses):
        overall = "FAIL"
    elif any(s == "INCONCLUSIVE" for s in statuses):
        overall = "INCONCLUSIVE"
    else:
        overall = "PASS"

    return {
        "schema": "vigilode.prereg-rl-n11.verdict.v1",
        "prereg_id": prereg["id"],
        "overall_verdict": overall,
        "governance": GOVERNANCE,
        "items": items,
        "cell_count": len(cells),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prereg", type=Path, required=True)
    parser.add_argument("--runs", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[3])
    args = parser.parse_args()

    result = evaluate(args.prereg, args.runs, args.root)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"overall_verdict": result["overall_verdict"], "item_statuses": {k: v["status"] for k, v in result["items"].items()}}, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
