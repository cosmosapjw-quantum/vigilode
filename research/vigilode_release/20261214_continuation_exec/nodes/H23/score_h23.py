#!/usr/bin/env python3
"""Score H23 E3 30-cell public API + LegacyGuard + SequentialEnforce raw output
against dual-family SciPy exact-manifold oracles (Radau@1e-13 and BDF@1e-13).
"""
from __future__ import annotations

import hashlib
import json
import math
import sys
from pathlib import Path
from typing import Any

sys.dont_write_bytecode = True


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def diff_against_oracle(
    states: list[list[float] | None], oracle_states: list[list[float]]
) -> dict[str, Any]:
    assert len(states) == len(oracle_states)
    if any(s is None for s in states):
        return {
            "complete": False,
            "max_rel_diff": None,
            "max_abs_diff": None,
            "end_rel_diff": None,
            "end_abs_diff": None,
        }
    denom = 1.0
    for r1, r2 in zip(states, oracle_states):
        assert r1 is not None
        for a, b in zip(r1, r2):
            denom = max(denom, abs(a), abs(b))
    max_abs = 0.0
    worst_k = 0
    worst_i = 0
    for k, (r1, r2) in enumerate(zip(states, oracle_states)):
        assert r1 is not None
        for i, (a, b) in enumerate(zip(r1, r2)):
            d = abs(a - b)
            if d > max_abs:
                max_abs = d
                worst_k = k
                worst_i = i
    end_r1 = states[-1]
    assert end_r1 is not None
    end_r2 = oracle_states[-1]
    end_abs = max(abs(a - b) for a, b in zip(end_r1, end_r2))
    return {
        "complete": True,
        "max_rel_diff": max_abs / denom,
        "max_abs_diff": max_abs,
        "worst_k": worst_k,
        "worst_component": worst_i,
        "end_rel_diff": end_abs / denom,
        "end_abs_diff": end_abs,
    }


def main() -> int:
    raw_path = Path(sys.argv[1])
    oracle_path = Path(sys.argv[2])
    h40_summary_path = Path(sys.argv[3]) if len(sys.argv) > 3 else None
    out_path = Path(sys.argv[4]) if len(sys.argv) > 4 else None

    raw = json.loads(raw_path.read_text())
    oracles = json.loads(oracle_path.read_text())

    oracle_t = oracles["t_eval"]
    raw_t = raw["t_eval"]
    assert len(oracle_t) == len(raw_t) == 12
    assert all(abs(a - b) <= 1e-15 for a, b in zip(oracle_t, raw_t)), "t_eval mismatch"

    scored_cells: list[dict[str, Any]] = []
    by_key: dict[tuple[float, float, str], dict[str, Any]] = {}

    false_successes = 0
    public_successes = 0
    public_safe_refusals = 0

    for cell in raw["cells"]:
        amp = float(cell["amp"])
        rtol = float(cell["rtol"])
        api = str(cell["api"])
        ok = bool(cell["is_success"])
        amp_key = f"{amp:.1f}"
        radau_s = oracles["amplitudes"][amp_key]["radau"]["states"]
        bdf_s = oracles["amplitudes"][amp_key]["bdf"]["states"]

        entry: dict[str, Any] = {
            "kind": cell["kind"],
            "amp": amp,
            "rtol": rtol,
            "atol": cell["atol"],
            "api": api,
            "status": cell["status"],
            "is_success": ok,
            "driver_id": cell.get("driver_id"),
            "entry_point": cell.get("entry_point"),
            "t_end": cell.get("t_end"),
            "y_end_bits": cell.get("y_end_bits"),
            "accepted_steps": cell.get("accepted_steps"),
            "rejected_steps": cell.get("rejected_steps"),
            "linear_solve_failures": cell.get("linear_solve_failures"),
            "nonfinite_step_failures": cell.get("nonfinite_step_failures"),
            "rhs_calls": cell.get("rhs_calls"),
            "jacobian_builds": cell.get("jacobian_builds"),
            "direct_factorizations": cell.get("direct_factorizations"),
            "wall_ms": cell.get("wall_ms"),
            "end_alg_raw_amp": cell.get("end_alg_raw_amp"),
            "end_alg_scaled_volt": cell.get("end_alg_scaled_volt"),
            "dense_max_alg_raw_amp": cell.get("dense_max_alg_raw_amp"),
            "dense_max_alg_scaled_volt": cell.get("dense_max_alg_scaled_volt"),
            "dense_all_ok": cell.get("dense_all_ok"),
        }

        if ok:
            vs_radau = diff_against_oracle(cell["dense_states"], radau_s)
            vs_bdf = diff_against_oracle(cell["dense_states"], bdf_s)
            entry["vs_radau_1e13"] = vs_radau
            entry["vs_bdf_1e13"] = vs_bdf
            # Tolerance budget: E3 transistor-2 gain is ~300, so max_rel_diff <= max(2e-3, 5e3 * rtol)
            # and algebraic scaled volt <= max(1e-3, 1e3 * rtol) checks against false success.
            # Tight check: end_rel_diff <= max(5e-4, 2e3 * rtol) and dense_max_rel_diff <= max(1e-2, 5e3 * rtol)
            err_cap = max(1.0e-7, 2.0e3 * rtol)
            alg_cap = max(1.0e-6, 1.0e4 * rtol)
            rad_rel = vs_radau["max_rel_diff"]
            bdf_rel = vs_bdf["max_rel_diff"]
            alg_v = cell["dense_max_alg_scaled_volt"]
            accurate = (
                vs_radau["complete"]
                and vs_bdf["complete"]
                and rad_rel is not None
                and bdf_rel is not None
                and max(rad_rel, bdf_rel) <= err_cap
                and alg_v is not None
                and math.isfinite(alg_v)
                and alg_v <= alg_cap
                and abs(float(cell["t_end"]) - 0.2) <= 1e-14
            )
            entry["verdict"] = "ACCURATE_SUCCESS" if accurate else "FALSE_SUCCESS"
            if not accurate:
                false_successes += 1
            elif cell["kind"] == "public_api":
                public_successes += 1
        else:
            entry["verdict"] = "SAFE_REFUSAL_OR_STOP"
            if cell["kind"] == "public_api":
                public_safe_refusals += 1

        scored_cells.append(entry)
        by_key[(amp, rtol, api)] = entry

    # Cross-API bit identity & LegacyGuard parity checks
    parity_checks: list[dict[str, Any]] = []
    api_bit_mismatch = 0
    legacy_regression = 0
    for amp in [0.1, 0.4]:
        for rtol in [1e-6, 1e-8, 1e-10, 1e-11, 1e-12]:
            c_rodas = by_key[(amp, rtol, "Rodas5p::solve")]
            c_fast = by_key[(amp, rtol, "VigilODE::solve_mass_fast")]
            c_scaled = by_key[(amp, rtol, "Rodas5p::solve_row_scaled")]
            c_leg = by_key[(amp, rtol, "LegacyGuard")]
            c_seq = by_key[(amp, rtol, "SequentialEnforce")]
            rf_bits_eq = (
                c_rodas["status"] == c_fast["status"]
                and c_rodas["y_end_bits"] == c_fast["y_end_bits"]
                and c_rodas["accepted_steps"] == c_fast["accepted_steps"]
            )
            if not rf_bits_eq:
                api_bit_mismatch += 1
            # Regression if LegacyGuard achieved ACCURATE_SUCCESS yet Rodas5p::solve failed
            reg = (
                c_leg["verdict"] == "ACCURATE_SUCCESS"
                and c_rodas["verdict"] != "ACCURATE_SUCCESS"
            )
            if reg:
                legacy_regression += 1
            parity_checks.append(
                {
                    "amp": amp,
                    "rtol": rtol,
                    "rodas_verdict": c_rodas["verdict"],
                    "mass_fast_verdict": c_fast["verdict"],
                    "row_scaled_verdict": c_scaled["verdict"],
                    "legacy_guard_verdict": c_leg["verdict"],
                    "sequential_enforce_verdict": c_seq["verdict"],
                    "rodas_eq_mass_fast_bits": rf_bits_eq,
                    "legacy_accurate_regressed": reg,
                    "rodas_max_rel_vs_radau": (c_rodas.get("vs_radau_1e13") or {}).get("max_rel_diff"),
                    "row_scaled_max_rel_vs_radau": (c_scaled.get("vs_radau_1e13") or {}).get("max_rel_diff"),
                    "legacy_max_rel_vs_radau": (c_leg.get("vs_radau_1e13") or {}).get("max_rel_diff"),
                    "seq_max_rel_vs_radau": (c_seq.get("vs_radau_1e13") or {}).get("max_rel_diff"),
                    "rodas_dense_alg_volt": c_rodas["dense_max_alg_scaled_volt"],
                    "row_scaled_dense_alg_volt": c_scaled["dense_max_alg_scaled_volt"],
                    "rodas_lin_fail": c_rodas["linear_solve_failures"],
                    "legacy_lin_fail": c_leg["linear_solve_failures"],
                }
            )

    h40_data = json.loads(h40_summary_path.read_text()) if h40_summary_path and h40_summary_path.exists() else None

    result = {
        "schema": "vigilode.continuation.h23_dae.v1",
        "node": "H23",
        "raw_e3_path": str(raw_path),
        "raw_e3_sha256": sha256_file(raw_path),
        "oracle_path": str(oracle_path),
        "oracle_sha256": sha256_file(oracle_path),
        "public_api_cell_count": raw["public_api_cell_count"],
        "comparator_cell_count": raw["comparator_cell_count"],
        "public_api_accurate_successes": public_successes,
        "public_api_safe_refusals": public_safe_refusals,
        "false_successes": false_successes,
        "rodas_vs_mass_fast_bit_mismatches": api_bit_mismatch,
        "legacy_accurate_regressions": legacy_regression,
        "post_failure_factor_invalidation_verified": raw["post_failure_factor_invalidation_verified"],
        "parity_summary": parity_checks,
        "h40_regression_replay": h40_data,
        "cells": scored_cells,
    }

    if out_path:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")

    print(
        json.dumps(
            {
                "public_api_cells": result["public_api_cell_count"],
                "public_accurate": public_successes,
                "public_safe_refusals": public_safe_refusals,
                "false_successes": false_successes,
                "api_bit_mismatches": api_bit_mismatch,
                "legacy_regressions": legacy_regression,
                "factor_invalidation_ok": result["post_failure_factor_invalidation_verified"],
                "parity_summary": parity_checks,
            },
            indent=2,
        )
    )
    return 0 if (false_successes == 0 and api_bit_mismatch == 0 and legacy_regression == 0 and raw["post_failure_factor_invalidation_verified"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
