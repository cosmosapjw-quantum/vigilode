#!/usr/bin/env python3
"""Execute Node RL-N1 follow-up re-measurements on the RL-N12 R2 runner."""
from __future__ import annotations

import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(REPO_ROOT / "benchmarks/adversarial_r2/orchestrator"))

from run_block_rotated import run_rotated_cell  # noqa: E402

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

CELLS: list[tuple[str, float, list[str], str, str]] = [
    # (case_id, rtol, arms, frozen_anchor_arm, candidate_arm)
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


def max_rel_err(states: list[list[float]], ref_states: list[list[float]]) -> float | None:
    if not states or not ref_states:
        return None
    if len(states) == len(ref_states):
        s_a, s_b = states, ref_states
    else:
        s_a, s_b = [states[-1]], [ref_states[-1]]
    denom = max(1.0, max(abs(x) for r in s_b for x in r))
    num = max(abs(a - b) for r1, r2 in zip(s_a, s_b) for a, b in zip(r1, r2))
    return num / denom


def main() -> int:
    preserved = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
    fixtures = preserved / "spec_fixtures.json"
    refs_doc = json.loads((preserved / "references/REFERENCES.json").read_text())
    refs_by_case = refs_doc.get("cases", refs_doc)
    frozen_ranges: dict[tuple[str, str, float], dict[str, Any]] = {}
    for line in (preserved / "raw_runs/RAW_RUNS.jsonl").read_text().splitlines():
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

    r2_root = REPO_ROOT / "benchmarks/adversarial_r2"
    rows = []
    q8_quotable_count = 0
    r1_quiet_count = 0
    for cid, rtol, arms, anchor_arm, cand_arm in CELLS:
        # Use frozen arm name mapping for unhoisted C1/C2 anchor lookup
        frozen_lookup_arm = "vigilode_rodas5p_banded" if anchor_arm == "vigilode_rodas5p_banded_unhoisted" else anchor_arm
        cell = run_rotated_cell(r2_root, fixtures, cid, rtol, arms, passes=2, warmups=2, repeats=7)
        ref_entry = refs_by_case.get(cid, {})
        ref_states = ref_entry.get("states") or ref_entry.get("ref_states") or []

        # Strip large state payloads after computing ref_rel_error to keep JSON compact
        arm_errors = {}
        for pr in cell["pass_records"]:
            for a, ad in pr["arms"].items():
                if a not in arm_errors:
                    arm_errors[a] = max_rel_err(ad.get("states") or [], ref_states)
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
        quiet_both_passes = all(pr["host_state"]["quiet_load_lt_0_5_and_sibling_idle"] for pr in cell["pass_records"])
        if in_frozen_range:
            q8_quotable_count += 1
        if quiet_both_passes and within_5pct:
            r1_quiet_count += 1

        rows.append(
            {
                "case_id": cid,
                "rtol": rtol,
                "anchor_arm": anchor_arm,
                "candidate_arm": cand_arm,
                "same_process_min_speedup_anchor_over_cand": speedup,
                "arm_rel_errors": arm_errors,
                "frozen_anchor_range": fr,
                "anchor_best_pass_median": anchor_med_best,
                "quotable_q8_inside_frozen_7rep_range": bool(in_frozen_range),
                "quotable_r1_load_lt_0_5_and_within_5pct": bool(quiet_both_passes and within_5pct),
                "summary": cell["summary"],
                "pass_host_states": [pr["host_state"] for pr in cell["pass_records"]],
            }
        )
        print(
            f"[RL-N1] {cid}@{rtol:.0e}: {anchor_arm}/{cand_arm} speedup={speedup:.2f}x "
            f"q8_in_range={in_frozen_range} load={cell['pass_records'][-1]['host_state']['load_end']['load_1m']:.2f}"
            if speedup is not None
            else f"[RL-N1] {cid}@{rtol:.0e}: incomplete",
            flush=True,
        )

    out_doc = {
        "schema": "vigilode.referee-exec-20261207.rl-n1.v1",
        "node_id": "RL-N1",
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "verdict": "NUMBERS_REPORTED_PROVISIONAL_THRESHOLD",
        "threshold_class": "UNGROUNDED_Q8",
        "governance": GOVERNANCE,
        "cells_measured": len(rows),
        "q8_quotable_cells": q8_quotable_count,
        "r1_quiet_and_within_5pct_cells": r1_quiet_count,
        "cells": rows,
    }
    out_path = REPO_ROOT / "research/referee_exec_20261207/RL-N1/RL_N1_FOLLOWUP_RESULTS.json"
    out_path.write_text(json.dumps(out_doc, indent=2) + "\n")
    print(
        json.dumps(
            {
                "verdict": out_doc["verdict"],
                "cells_measured": len(rows),
                "q8_quotable_cells": q8_quotable_count,
                "r1_quiet_and_within_5pct_cells": r1_quiet_count,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
