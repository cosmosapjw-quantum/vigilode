#!/usr/bin/env python3
"""5-ecosystem model value parity (B4 / D-03) and isolated model cost table (B3 / D-04)
for VIGILODE-ADV-BENCH-R2-20261207 (RL-N12).

Runs Rust, C, Fortran, Julia, and Python runners pinned to core 2 (`taskset -c 2`, 1T),
checks f(probe) and J(probe)*v agreement to <= 1e-12 across all 5 ecosystems, measures
isolated ns/rhs and ns/jac_or_jvp, and flags cells where compiled native ratio > 1.25x
(Q7(c) analogy bound; provisional).
"""
from __future__ import annotations

import argparse
import json
import math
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
MODEL_COST_BOUND_Q7C = 1.25  # ANALOGY (provisional per Q7(c))


def rel_err_vec(a: list[float], b: list[float]) -> float:
    if len(a) != len(b):
        return float("inf")
    denom = max(1.0, max((abs(x) for x in a), default=0.0), max((abs(x) for x in b), default=0.0))
    num = max((abs(x - y) for x, y in zip(a, b)), default=0.0)
    return num / denom


def run_pinned(cmd: list[str], extra_env: dict[str, str] | None = None, timeout: float = 300.0) -> str:
    env = os.environ.copy()
    env.update(
        {
            "OMP_NUM_THREADS": "1",
            "OPENBLAS_NUM_THREADS": "1",
            "MKL_NUM_THREADS": "1",
            "RAYON_NUM_THREADS": "1",
            "JULIA_NUM_THREADS": "1",
            "JULIA_PKG_OFFLINE": "true",
        }
    )
    if extra_env:
        env.update(extra_env)
    full = ["taskset", "-c", "2", *cmd]
    proc = subprocess.run(full, env=env, capture_output=True, text=True, timeout=timeout)
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(full)}\nSTDERR:\n{proc.stderr[:1200]}")
    return proc.stdout


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument(
        "--fixtures",
        type=Path,
        default=Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/spec_fixtures.json"),
    )
    ap.add_argument(
        "--out-dir",
        type=Path,
        default=Path(__file__).resolve().parents[3] / "research/vigilode_release/20261207_adversarial_r2",
    )
    args = ap.parse_args()

    r2_root = Path(__file__).resolve().parents[1]
    rust_bin = r2_root / "rust_runner/target/measurement/rust_bench"
    c_bin = r2_root / "c_runner/build/c_sundials_bench"
    fortran_py = r2_root / "fortran_runner/run_fortran.py"
    julia_py = r2_root / "julia_runner/run_julia.py"
    python_py = r2_root / "python_runner/run_python.py"
    py_venv_bin = Path("/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench/ext_env/py_venv/bin/python")
    py_exec = str(py_venv_bin) if py_venv_bin.is_file() else sys.executable

    args.out_dir.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as td:
        tdp = Path(td)

        # ---- 1. Five-ecosystem Parity (B4 / D-03) ----
        w_par = HostBlockWindow().start()
        p_rust_out = tdp / "par_rust.json"
        p_c_out = tdp / "par_c.json"
        p_fort_out = tdp / "par_fortran.json"
        p_julia_out = tdp / "par_julia.json"
        p_py_out = tdp / "par_python.json"

        run_pinned([str(rust_bin), "--fixtures", str(args.fixtures), "--mode", "parity", "--out", str(p_rust_out)])
        run_pinned([str(c_bin), "--fixtures", str(args.fixtures), "--mode", "parity", "--case", "all", "--out", str(p_c_out)])
        run_pinned([sys.executable, str(fortran_py), "--fixtures", str(args.fixtures), "--mode", "parity", "--case", "all", "--out", str(p_fort_out)])
        run_pinned([sys.executable, str(julia_py), "--fixtures", str(args.fixtures), "--mode", "parity", "--case", "all", "--out", str(p_julia_out)])
        run_pinned([py_exec, str(python_py), "--fixtures", str(args.fixtures), "--mode", "parity", "--case", "all", "--out", str(p_py_out)])
        par_host = w_par.stop()

        par_rust = {r["case_id"]: r for r in json.loads(p_rust_out.read_text())["cases"]}
        par_c = json.loads(p_c_out.read_text())["cases"]
        par_fort = {r["case_id"]: r for r in json.loads(p_fort_out.read_text())["cases"]}
        par_julia = json.loads(p_julia_out.read_text())["cases"]
        par_py = json.loads(p_py_out.read_text())["cases"]

        parity_rows: dict[str, Any] = {}
        max_fy0_err_all = 0.0
        max_f_err_all = 0.0
        max_jv_err_all = 0.0
        all_parity_pass = True

        for cid in sorted(par_rust.keys()):
            r_fy0 = par_rust[cid]["f_y0"]
            r_f = par_rust[cid]["rhs"]
            r_jv = par_rust[cid]["jvp"]
            ecos = {}
            for eco, src, fy0_key, f_key, jv_key in [
                ("c", par_c.get(cid), "f_y0", "f_probe", "jvp_probe"),
                ("fortran", par_fort.get(cid), "f0", "f_probe", "jv_probe"),
                ("julia", par_julia.get(cid), "f_y0", "f_probe", "jvp_probe"),
                ("python", par_py.get(cid), "f_y0", "f_probe", "jv_probe"),
            ]:
                if src is None:
                    ecos[eco] = {"present": False}
                    continue
                efy0 = rel_err_vec(r_fy0, src[fy0_key]) if fy0_key in src else float("inf")
                ef = rel_err_vec(r_f, src[f_key])
                ejv = rel_err_vec(r_jv, src[jv_key])
                ok = (efy0 <= PARITY_TOL) and (ef <= PARITY_TOL) and (ejv <= PARITY_TOL)
                max_fy0_err_all = max(max_fy0_err_all, efy0)
                max_f_err_all = max(max_f_err_all, ef)
                max_jv_err_all = max(max_jv_err_all, ejv)
                if not ok:
                    all_parity_pass = False
                ecos[eco] = {
                    "present": True,
                    "f_y0_rel_err": efy0,
                    "f_probe_rel_err": ef,
                    "jv_probe_rel_err": ejv,
                    "ok": ok,
                }
            parity_rows[cid] = ecos

        parity_doc = {
            "schema": "vigilode.adv-bench-r2.model-parity.v1",
            "unit": "VIGILODE-ADV-BENCH-R2-20261207",
            "timestamp_utc": datetime.now(timezone.utc).isoformat(),
            "governance": GOVERNANCE,
            "parity_tolerance": PARITY_TOL,
            "reference_ecosystem": "rust_hoisted",
            "cases_checked": len(parity_rows),
            "max_f_y0_rel_err": max_fy0_err_all,
            "max_f_probe_rel_err": max_f_err_all,
            "max_jv_probe_rel_err": max_jv_err_all,
            "all_pass": all_parity_pass,
            "host_state": par_host,
            "cases": parity_rows,
        }
        (args.out_dir / "MODEL_PARITY_R2.json").write_text(json.dumps(parity_doc, indent=2) + "\n")

        # ---- 2. Five-ecosystem Isolated Model Cost Table (B3 / D-04) ----
        w_cost = HostBlockWindow().start()
        c_rust_out = tdp / "cost_rust.json"
        c_rust_un_out = tdp / "cost_rust_unhoisted.json"
        c_c_out = tdp / "cost_c.json"
        c_fort_out = tdp / "cost_fortran.json"
        c_julia_out = tdp / "cost_julia.json"
        c_py_out = tdp / "cost_python.json"

        run_pinned([str(rust_bin), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--out", str(c_rust_out)])
        run_pinned([str(rust_bin), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--legacy-unhoisted-c1c2", "--out", str(c_rust_un_out)])
        run_pinned([str(c_bin), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--out", str(c_c_out)])
        run_pinned([sys.executable, str(fortran_py), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--out", str(c_fort_out)])
        run_pinned([sys.executable, str(julia_py), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--out", str(c_julia_out)])
        run_pinned([py_exec, str(python_py), "--fixtures", str(args.fixtures), "--mode", "model_cost", "--case", "all", "--out", str(c_py_out)])
        cost_host = w_cost.stop()

        by_eco = {
            "rust": {r["case_id"]: r for r in json.loads(c_rust_out.read_text())["cases"]},
            "rust_legacy_unhoisted_c1c2": {r["case_id"]: r for r in json.loads(c_rust_un_out.read_text())["cases"]},
            "c": {r["case_id"]: r for r in json.loads(c_c_out.read_text())["cases"]},
            "fortran": {r["case_id"]: r for r in json.loads(c_fort_out.read_text())["cases"]},
            "julia": {r["case_id"]: r for r in json.loads(c_julia_out.read_text())["cases"]},
            "python": {r["case_id"]: r for r in json.loads(c_py_out.read_text())["cases"]},
        }

        cost_rows = []
        flagged_native_rhs = []
        flagged_native_jac = []
        flagged_native_any = []
        flagged_all5_rhs = []
        for cid in sorted(by_eco["rust"].keys()):
            ecos_data = {}
            native_rhs = []
            all5_rhs = []
            native_jac_by_kind: dict[str, list[float]] = {}
            for eco in ["rust", "c", "fortran", "julia", "python"]:
                row = by_eco[eco].get(cid)
                if row is not None:
                    jkind = row["jac_kind"]
                    jmed = None if (jkind == "unavailable" or row["jac_ns_median"] < 0) else row["jac_ns_median"]
                    jmin = None if (jkind == "unavailable" or row["jac_ns_min"] < 0) else row["jac_ns_min"]
                    ecos_data[eco] = {
                        "rhs_ns_median": row["rhs_ns_median"],
                        "rhs_ns_min": row["rhs_ns_min"],
                        "jac_kind": jkind,
                        "jac_ns_median": jmed,
                        "jac_ns_min": jmin,
                    }
                    all5_rhs.append(row["rhs_ns_min"])
                    if eco in ("rust", "c", "fortran", "julia"):
                        native_rhs.append(row["rhs_ns_min"])
                        if jmin is not None and jmin > 0:
                            native_jac_by_kind.setdefault(jkind, []).append(jmin)
            native_ratio = max(native_rhs) / max(1e-9, min(native_rhs)) if len(native_rhs) >= 2 else 1.0
            all5_ratio = max(all5_rhs) / max(1e-9, min(all5_rhs)) if len(all5_rhs) >= 2 else 1.0
            jac_kind_ratios = {
                jk: (max(vals) / max(1e-9, min(vals)))
                for jk, vals in native_jac_by_kind.items()
                if len(vals) >= 2
            }
            native_jac_ratio = max(jac_kind_ratios.values()) if jac_kind_ratios else None
            flag_native_rhs = native_ratio > MODEL_COST_BOUND_Q7C
            flag_native_jac = (native_jac_ratio is not None) and (native_jac_ratio > MODEL_COST_BOUND_Q7C)
            flag_native_any = flag_native_rhs or flag_native_jac
            flag_all5 = all5_ratio > MODEL_COST_BOUND_Q7C
            if flag_native_rhs:
                flagged_native_rhs.append(cid)
            if flag_native_jac:
                flagged_native_jac.append(cid)
            if flag_native_any:
                flagged_native_any.append(cid)
            if flag_all5:
                flagged_all5_rhs.append(cid)
            entry: dict[str, Any] = {
                "case_id": cid,
                "n": by_eco["rust"][cid]["n"],
                "ecosystems": ecos_data,
                "compiled_native_rhs_min_ratio": native_ratio,
                "compiled_native_jac_min_ratio_by_kind": jac_kind_ratios,
                "compiled_native_jac_min_ratio": native_jac_ratio,
                "all5_rhs_min_ratio": all5_ratio,
                "flagged_native_rhs_gt_1_25x": flag_native_rhs,
                "flagged_native_jac_gt_1_25x": flag_native_jac,
                "flagged_native_gt_1_25x": flag_native_any,
                "flagged_all5_gt_1_25x": flag_all5,
            }
            if cid in ("C1_imex6_noncommuting_band_n256", "C2_imex6_noncommuting_band_n1024"):
                un_row = by_eco["rust_legacy_unhoisted_c1c2"][cid]
                entry["rust_legacy_unhoisted_rhs_ns_min"] = un_row["rhs_ns_min"]
                entry["rust_hoist_rhs_speedup"] = un_row["rhs_ns_min"] / max(1e-9, by_eco["rust"][cid]["rhs_ns_min"])
            cost_rows.append(entry)

        cost_doc = {
            "schema": "vigilode.adv-bench-r2.model-cost-table.v1",
            "unit": "VIGILODE-ADV-BENCH-R2-20261207",
            "timestamp_utc": datetime.now(timezone.utc).isoformat(),
            "governance": GOVERNANCE,
            "threshold_bound": MODEL_COST_BOUND_Q7C,
            "threshold_class": "ANALOGY_PROVISIONAL_Q7C",
            "cases_measured": len(cost_rows),
            "flagged_compiled_native_rhs_count": len(flagged_native_rhs),
            "flagged_compiled_native_jac_count": len(flagged_native_jac),
            "flagged_compiled_native_count": len(flagged_native_any),
            "flagged_compiled_native_cases": flagged_native_any,
            "flagged_all5_count": len(flagged_all5_rhs),
            "host_state": cost_host,
            "cases": cost_rows,
        }
        (args.out_dir / "MODEL_COST_TABLE.json").write_text(json.dumps(cost_doc, indent=2) + "\n")

        print(
            json.dumps(
                {
                    "parity_cases": len(parity_rows),
                    "parity_all_pass": all_parity_pass,
                    "max_f_y0_rel_err": max_fy0_err_all,
                    "max_f_probe_rel_err": max_f_err_all,
                    "max_jv_probe_rel_err": max_jv_err_all,
                    "cost_cases": len(cost_rows),
                    "flagged_compiled_native_rhs_count": len(flagged_native_rhs),
                    "flagged_compiled_native_jac_count": len(flagged_native_jac),
                    "flagged_compiled_native_any_count": len(flagged_native_any),
                    "c1_hoist_speedup": next(
                        (r.get("rust_hoist_rhs_speedup") for r in cost_rows if r["case_id"] == "C1_imex6_noncommuting_band_n256"),
                        None,
                    ),
                    "c2_hoist_speedup": next(
                        (r.get("rust_hoist_rhs_speedup") for r in cost_rows if r["case_id"] == "C2_imex6_noncommuting_band_n1024"),
                        None,
                    ),
                },
                indent=2,
            )
        )
        return 0 if all_parity_pass else 1


if __name__ == "__main__":
    sys.exit(main())
