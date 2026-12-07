#!/usr/bin/env python3
"""League summary filter for VIGILODE-ADV-BENCH-R2-20261207 (RL-N12 B3 / Q7(c)).

Reads MODEL_COST_TABLE.json and block-run JSON records and enforces the Q7(c) rule:
cells flagged with cross-ecosystem model cost ratio > 1.25x are excluded from league
summaries and listed explicitly in `excluded_model_cost_cells`.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}


def filter_records_by_model_cost(
    cost_table: dict[str, Any],
    records: list[dict[str, Any]],
) -> dict[str, Any]:
    flagged = {
        row["case_id"]
        for row in cost_table.get("cases", [])
        if row.get("flagged_native_gt_1_25x")
    }
    admitted = []
    excluded = []
    for rec in records:
        cid = rec.get("case_id")
        if cid in flagged:
            excluded.append(cid)
        else:
            admitted.append(rec)
    return {
        "schema": "vigilode.adv-bench-r2.league-filter.v1",
        "unit": "VIGILODE-ADV-BENCH-R2-20261207",
        "governance": GOVERNANCE,
        "model_cost_bound": cost_table.get("threshold_bound", 1.25),
        "threshold_class": cost_table.get("threshold_class", "ANALOGY_PROVISIONAL_Q7C"),
        "admitted_count": len(admitted),
        "excluded_count": len(excluded),
        "excluded_model_cost_cells": sorted(set(excluded)),
        "admitted_records": admitted,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--model-cost", type=Path, required=True)
    ap.add_argument("--records", type=Path, required=True)
    ap.add_argument("--out", type=Path, default=None)
    args = ap.parse_args()
    cost_table = json.loads(args.model_cost.read_text())
    raw = json.loads(args.records.read_text())
    recs = raw if isinstance(raw, list) else raw.get("records", [raw])
    out = filter_records_by_model_cost(cost_table, recs)
    text = json.dumps(out, indent=2) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text)
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
