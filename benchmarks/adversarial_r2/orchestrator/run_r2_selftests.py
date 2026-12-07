#!/usr/bin/env python3
"""Self-test suite for VIGILODE-ADV-BENCH-R2-20261207 (RL-N12 B1..B9, D-01, D-02, D-05, D-06, D-07)."""
from __future__ import annotations

import hashlib
import json
import os
import subprocess
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from host_state import HostBlockWindow

GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}

PARITY_TOL = 1.0e-12


def tree_hash(root: Path, rel: str) -> dict[str, Any]:
    files = {}
    for p in sorted((root / rel).rglob("*")):
        if p.is_file():
            files[str(p.relative_to(root))] = hashlib.sha256(p.read_bytes()).hexdigest()
    return {
        "file_count": len(files),
        "tree_sha256": hashlib.sha256(json.dumps(files, sort_keys=True).encode()).hexdigest(),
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


def run_rust(bin_path: Path, args_list: list[str]) -> dict[str, Any]:
    env = os.environ.copy()
    env.update({"RAYON_NUM_THREADS": "1", "OMP_NUM_THREADS": "1", "OPENBLAS_NUM_THREADS": "1"})
    with tempfile.NamedTemporaryFile(suffix=".json", delete=False) as tf:
        out_p = Path(tf.name)
    try:
        cmd = ["taskset", "-c", "2", str(bin_path), *args_list, "--out", str(out_p)]
        proc = subprocess.run(cmd, env=env, capture_output=True, text=True, timeout=180.0)
        if proc.returncode != 0:
            raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stderr}")
        return json.loads(out_p.read_text())
    finally:
        if out_p.exists():
            out_p.unlink()


def main() -> int:
    repo_root = Path(__file__).resolve().parents[3]
    r2_root = repo_root / "benchmarks/adversarial_r2"
    rust_bin = r2_root / "rust_runner/target/measurement/rust_bench"
    rust_alloc_bin = r2_root / "rust_runner/target/measurement/rust_bench_alloc"
    preserved = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench")
    fixtures = preserved / "spec_fixtures.json"
    frozen_raw = preserved / "raw_runs/RAW_RUNS.jsonl"
    frozen_refs = json.loads((preserved / "references/REFERENCES.json").read_text())
    refs_by_case = frozen_refs.get("cases", frozen_refs)
    out_path = repo_root / "research/vigilode_release/20261207_adversarial_r2/SELFTEST_RECEIPT_R2.json"

    # D-01 / B2: Frozen trees byte-identical
    pre_hash = json.loads((repo_root / "research/referee_exec_20261207/RL-N12/FROZEN_TREES_PRE_HASH.json").read_text())
    d01_checks = {}
    d01_ok = True
    for rel, expected in pre_hash.items():
        actual = tree_hash(repo_root, rel)
        ok = actual == expected
        d01_checks[rel] = {"expected": expected, "actual": actual, "ok": ok}
        d01_ok = d01_ok and ok

    # Load representative frozen records from RAW_RUNS.jsonl
    target_frozen = [
        ("A1_robertson_1e11", "vigilode_rodas5p_dense", 1e-6, True),
        ("A2_hires", "vigilode_rodas5p_dense", 1e-6, True),
        ("B1_midpoint_bubble_prothero", "vigilode_rodas5p_dense", 1e-6, True),
        ("C1_imex6_noncommuting_band_n256", "vigilode_rodas5p_banded", 1e-6, True),
        ("C3_periodic_burgers_react_n256", "vigilode_rodas5p_dense", 1e-6, True),
        ("C4_brusselator_2d_sparse_n512", "vigilode_rodas5p_sparse", 1e-6, True),
        ("D7_adr_2d_mf_n4096", "vigilode_rodas5p_mf", 1e-6, False),
        ("E1_robertson_dae", "vigilode_rodas5p_mass", 1e-6, True),
    ]
    wanted_keys = {(c, a, r) for c, a, r, _ in target_frozen}
    frozen_map: dict[tuple[str, str, float], dict[str, Any]] = {}
    for line in frozen_raw.read_text().splitlines():
        if not line.strip():
            continue
        row = json.loads(line)
        if row.get("timing_mode") != "warm":
            continue
        key = (row.get("case_id"), row.get("arm"), float(row.get("rtol", -1.0)))
        if key in wanted_keys and key not in frozen_map:
            frozen_map[key] = row

    def ref_rel_errors(cid: str, states: list[list[float]]) -> tuple[float | None, float | None]:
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

    # D-02 (frozen arm state parity <= 1e-12) & D-05 (linear_solves == 0.5 * frozen double-counted on direct arms)
    w_d02 = HostBlockWindow().start()
    d02_rows = []
    d02_ok = True
    d05_rows = []
    d05_ok = True
    for cid, arm, rtol, is_direct in target_frozen:
        f_row = frozen_map.get((cid, arm, rtol))
        if f_row is None:
            d02_rows.append({"case_id": cid, "arm": arm, "rtol": rtol, "ok": False, "error": "missing frozen record"})
            d02_ok = False
            continue
        r2_row = run_rust(
            rust_bin,
            ["--fixtures", str(fixtures), "--mode", "solve", "--case", cid, "--arm", arm, "--rtol", str(rtol), "--warmups", "1", "--repeats", "1"],
        )
        if f_row.get("states"):
            diff = max_rel_state_diff(f_row["states"], r2_row["states"])
            ok_state = (r2_row["terminal_state"] == f_row["terminal_state"]) and (diff <= PARITY_TOL)
            d02_rows.append(
                {
                    "case_id": cid,
                    "arm": arm,
                    "rtol": rtol,
                    "mode": "direct_full_states",
                    "terminal_state": r2_row["terminal_state"],
                    "max_rel_state_diff": diff,
                    "ok": ok_state,
                }
            )
        else:
            r2_rel, r2_end = ref_rel_errors(cid, r2_row["states"])
            f_rel = f_row.get("rel_error")
            f_end = f_row.get("endpoint_rel_error")
            rel_diff = abs(r2_rel - f_rel) if (r2_rel is not None and f_rel is not None) else float("inf")
            end_diff = abs(r2_end - f_end) if (r2_end is not None and f_end is not None) else float("inf")
            steps_match = (
                r2_row["work"].get("accepted_steps") == f_row["work"].get("accepted_steps")
                and r2_row["work"].get("rejected_steps") == f_row["work"].get("rejected_steps")
                and r2_row["work"].get("rhs_evals") == f_row["work"].get("rhs_evals")
            )
            ok_state = (
                r2_row["terminal_state"] == f_row["terminal_state"]
                and rel_diff <= PARITY_TOL
                and end_diff <= PARITY_TOL
                and steps_match
            )
            d02_rows.append(
                {
                    "case_id": cid,
                    "arm": arm,
                    "rtol": rtol,
                    "mode": "reference_error_and_work_parity_large_pde",
                    "terminal_state": r2_row["terminal_state"],
                    "frozen_rel_error": f_rel,
                    "r2_rel_error": r2_rel,
                    "rel_error_abs_diff": rel_diff,
                    "end_error_abs_diff": end_diff,
                    "steps_and_rhs_exact_match": steps_match,
                    "ok": ok_state,
                }
            )
        d02_ok = d02_ok and ok_state
        f_ls = f_row["work"].get("linear_solves")
        r2_ls = r2_row["work"].get("linear_solves")
        if is_direct:
            ok_ls = (f_ls is not None) and (r2_ls is not None) and (f_ls == 2 * r2_ls)
        else:
            ok_ls = (f_ls is not None) and (r2_ls is not None) and (f_ls == r2_ls)
        d05_ok = d05_ok and ok_ls
        d05_rows.append(
            {
                "case_id": cid,
                "arm": arm,
                "is_direct": is_direct,
                "frozen_linear_solves": f_ls,
                "r2_linear_solves": r2_ls,
                "ratio_r2_over_frozen": (float(r2_ls) / float(f_ls)) if (f_ls and r2_ls is not None) else None,
                "ok": ok_ls,
            }
        )
    host_d02 = w_d02.stop()

    # D-06 / B8: prepared_sparse in alloc mode
    alloc_pos = run_rust(rust_alloc_bin, ["--selftest", "alloc-positive"])
    alloc_ps = run_rust(
        rust_alloc_bin,
        [
            "--fixtures",
            str(fixtures),
            "--mode",
            "alloc",
            "--case",
            "C4_brusselator_2d_sparse_n512",
            "--arm",
            "vigilode_rodas5p_prepared_sparse",
            "--rtol",
            "1e-6",
            "--warmups",
            "1",
            "--repeats",
            "1",
        ],
    )
    d06_ok = (
        bool(alloc_pos.get("passed"))
        and alloc_ps["terminal_state"] == "COMPLETE_OK"
        and alloc_ps["alloc_calls"] is not None
        and alloc_ps["alloc_bytes"] is not None
        and alloc_ps["diagnostics"].get("setup_alloc_calls") is not None
    )

    # B6: 3 registered RL-N2 L2_structured arms via MethodRegistry
    b6_cases = [
        ("E1_robertson_dae", "vigilode_reg_mass_fast", 1e-6),
        ("C3_periodic_burgers_react_n256", "vigilode_reg_sparse_dense", 1e-6),
        ("D7_adr_2d_mf_n4096", "vigilode_reg_mf_column_tested_fast", 1e-6),
    ]
    b6_rows = []
    b6_ok = True
    for cid, arm, rtol in b6_cases:
        rec = run_rust(
            rust_bin,
            ["--fixtures", str(fixtures), "--mode", "solve", "--case", cid, "--arm", arm, "--rtol", str(rtol), "--warmups", "1", "--repeats", "1"],
        )
        ok = (
            rec["terminal_state"] == "COMPLETE_OK"
            and rec["league"] == "L2_structured"
            and bool(rec["diagnostics"].get("registered_route"))
        )
        b6_ok = b6_ok and ok
        b6_rows.append(
            {
                "case_id": cid,
                "arm": arm,
                "league": rec["league"],
                "terminal_state": rec["terminal_state"],
                "registered_route": rec["diagnostics"].get("registered_route"),
                "executed_entry_point": rec["diagnostics"].get("executed_entry_point"),
                "executed_stage_client": rec["diagnostics"].get("executed_stage_client"),
                "linear_solves": rec["work"].get("linear_solves"),
                "ok": ok,
            }
        )

    # D-07 / B9: host state recorder populated
    d07_ok = (
        host_d02["pinned_core"] == 2
        and host_d02["smt_sibling"] == 14
        and host_d02["pinned_core_busy_pct"] is not None
        and host_d02["smt_sibling_busy_pct"] is not None
        and host_d02["load_start"]["load_1m"] >= 0.0
    )

    receipt = {
        "schema": "vigilode.adv-bench-r2.selftest-receipt.v1",
        "unit": "VIGILODE-ADV-BENCH-R2-20261207",
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "governance": GOVERNANCE,
        "checks": {
            "D-01_frozen_trees_unchanged": {"ok": d01_ok, "trees": d01_checks},
            "D-02_frozen_arms_state_parity": {"ok": d02_ok, "tolerance": PARITY_TOL, "rows": d02_rows},
            "D-05_linear_solves_single_count": {"ok": d05_ok, "rows": d05_rows},
            "D-06_prepared_sparse_alloc_mode": {
                "ok": d06_ok,
                "alloc_positive_control": alloc_pos,
                "prepared_sparse_record": {
                    "case_id": alloc_ps["case_id"],
                    "arm": alloc_ps["arm"],
                    "terminal_state": alloc_ps["terminal_state"],
                    "hotloop_alloc_calls": alloc_ps["alloc_calls"],
                    "hotloop_alloc_bytes": alloc_ps["alloc_bytes"],
                    "setup_alloc_calls": alloc_ps["diagnostics"].get("setup_alloc_calls"),
                    "setup_alloc_bytes": alloc_ps["diagnostics"].get("setup_alloc_bytes"),
                },
            },
            "B6_registered_l2_structured_arms": {"ok": b6_ok, "rows": b6_rows},
            "D-07_host_state_recorded": {"ok": d07_ok, "host_state": host_d02},
        },
        "all_pass": bool(d01_ok and d02_ok and d05_ok and d06_ok and b6_ok and d07_ok),
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(receipt, indent=2) + "\n")
    print(
        json.dumps(
            {
                "all_pass": receipt["all_pass"],
                "summary": {k: v["ok"] for k, v in receipt["checks"].items()},
            },
            indent=2,
        )
    )
    return 0 if receipt["all_pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
