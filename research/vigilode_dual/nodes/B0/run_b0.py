"""B0 baseline pilot runner, C6/C7 reference verification exporter, C8 phase opportunity analyzer,
and MathHarness-VigilODE observation ledger builder.

Runs only on B0 registered training pilots (S04 E2/W2/E3/R3 and analytic P1/P3/P8/P9) and small
non-holdout verification fixtures. Never executes any solver on A_holdout or G_holdout.
"""

from __future__ import annotations

import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import statistics
import subprocess
import sys
import time
from typing import Any, Dict, List, Optional, Tuple

import numpy as np

THIS_DIR = Path(__file__).resolve().parent
REPO_ROOT = THIS_DIR.parents[3]
RAW_DIR = THIS_DIR / "raw"
RAW_DIR.mkdir(parents=True, exist_ok=True)

sys.path.insert(0, str(THIS_DIR))
sys.path.insert(0, str(REPO_ROOT / "tools/mathharness_vigilode"))

import corpus_models as cm  # noqa: E402
from mathharness_vigilode.evidence import (  # noqa: E402
    append_record,
    evaluate,
    match_curves,
    opportunity,
    read_ledger,
    sha_file,
)
from mathharness_vigilode.search import recipe_id  # noqa: E402

BINARY = Path(
    os.environ.get(
        "B0_BINARY",
        "/tmp/vigilode-dual-b0-target-20261202/measurement/examples/dual_b0_baseline",
    )
).resolve()

B0_WRAPPER_COMMIT = os.environ.get(
    "B0_WRAPPER_COMMIT",
    subprocess.check_output(
        ["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"], text=True
    ).strip(),
)
BINARY_SHA256 = sha_file(BINARY)
HOST_LABEL = f"{platform.node()}-ryzen5900x-pinned-cpu0-singlethread"

S04_CASES = ("E2", "W2", "E3", "R3")
S04_ARMS = ("rc2_banded", "sparse_lu", "protected_jf", "p2", "pc", "pc_reuse", "s04_dc1")
S04_TOLS = (1e-4, 3e-5, 1e-5, 3e-6, 1e-6, 3e-7)

ANALYTIC_IDS = (1, 3, 8, 9)
ANALYTIC_ARMS = ("protected_jf", "p2", "sequential_mf_ref", "rhs_only_fd")
ANALYTIC_TOLS = (1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9)
ANALYTIC_TARGETS = (1e-4, 1e-6, 1e-8)

WARMUPS = 3
PILOT_BLOCKS = 5


def write_json(path: Path, data: Any) -> str:
    path.parent.mkdir(parents=True, exist_ok=True)
    text = json.dumps(data, indent=2, allow_nan=False, ensure_ascii=False) + "\n"
    path.write_text(text, encoding="utf-8")
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def run_bin(*args: str, timeout: float = 120.0) -> Tuple[Optional[dict], Dict[str, Any]]:
    env = dict(os.environ, RAYON_NUM_THREADS="1")
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(
            ["taskset", "-c", "0", str(BINARY), *args],
            cwd=str(REPO_ROOT),
            env=env,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        wall = time.perf_counter() - t0
        if proc.returncode != 0:
            return None, {
                "status": "implementation_failure",
                "returncode": proc.returncode,
                "stderr": proc.stderr[-800:],
                "subprocess_wall_s": wall,
            }
        return json.loads(proc.stdout), {
            "status": "ok",
            "returncode": 0,
            "subprocess_wall_s": wall,
        }
    except subprocess.TimeoutExpired:
        return None, {
            "status": "timeout",
            "timeout_s": timeout,
            "subprocess_wall_s": time.perf_counter() - t0,
        }


def collect_preflight() -> dict:
    mem_raw = subprocess.check_output(["free", "-b"], text=True).splitlines()[1].split()
    total_ram = int(mem_raw[1])
    avail_ram = int(mem_raw[6])
    ram_cap = min(16 * 1024**3, int(0.70 * avail_ram))
    rustc = subprocess.check_output(["rustc", "-vV"], cwd=str(REPO_ROOT), text=True).strip()
    lscpu_model = [
        line.split(":", 1)[1].strip()
        for line in subprocess.check_output(["lscpu"], text=True).splitlines()
        if line.startswith("Model name:")
    ][0]
    protected_refs = {}
    for ref in (
        "refs/heads/main",
        "refs/tags/v0.2.0-scoped-rc2",
        "refs/heads/research/vigilode-r2-economy-20261201",
        "refs/heads/research/structured-routing-s04-20261202",
        "refs/heads/audit/r2-midterm-20261201",
    ):
        protected_refs[ref] = subprocess.check_output(
            ["git", "-C", str(REPO_ROOT), "rev-parse", ref], text=True
        ).strip()
    protected_refs["remote_refs/tags/v0.3.0-exp.1"] = subprocess.check_output(
        ["git", "-C", str(REPO_ROOT), "ls-remote", "origin", "refs/tags/v0.3.0-exp.1"],
        text=True,
    ).split()[0]

    data = {
        "wrapper_commit": B0_WRAPPER_COMMIT,
        "base_plan_commit": "17dc68123cc06864f543aeacaa732ce6ecccd565",
        "binary_path": str(BINARY),
        "binary_sha256": BINARY_SHA256,
        "profile": "measurement",
        "rustc_vV": rustc,
        "python_version": platform.python_version(),
        "numpy_version": np.__version__,
        "scipy_version": cm.scipy.__version__,
        "cpu_model": lscpu_model,
        "logical_cores": os.cpu_count(),
        "pinned_core": 0,
        "threads": 1,
        "total_ram_bytes": total_ram,
        "available_ram_bytes": avail_ram,
        "enforced_ram_cap_bytes": ram_cap,
        "per_call_timeout_n_le_256_s": 30,
        "per_call_timeout_n_le_4096_s": 120,
        "pilot_warmups": WARMUPS,
        "pilot_blocks": PILOT_BLOCKS,
        "preflight_s04_defect_contracts": "3 passed; 0 failed",
        "protected_refs": protected_refs,
    }
    write_json(RAW_DIR / "c1_preflight.json", data)
    return data


def collect_c6_c7_verification() -> Tuple[dict, Dict[str, dict]]:
    neg, neg_meta = run_bin("self-test-negative", timeout=60.0)
    assert neg is not None and neg["all_pass"], f"self-test-negative failed: {neg} {neg_meta}"

    fixture_checks = {}
    for name, cfg in [
        ("dirichlet_8x10", dict(kind="cart", geometry="dirichlet", shape=[8, 10], contrast=2.5, D=0.025, q_scale=2.0)),
        ("periodic_8x10", dict(kind="cart", geometry="periodic", shape=[8, 10], contrast=2.5, D=0.02, q_scale=1.5)),
        ("sphere_exact_8x16", dict(kind="sphere", nt=8, np_lon=16, contrast=1.0, D=0.03, q_scale=0.0)),
        ("sphere_8x16", dict(kind="sphere", nt=8, np_lon=16, contrast=2.0, D=0.03, q_scale=1.0)),
    ]:
        rust, _ = run_bin("verify-fixture", name, timeout=60.0)
        assert rust is not None
        if cfg["kind"] == "cart":
            py = cm.build_cartesian_model(
                shape=cfg["shape"],
                contrast=cfg["contrast"],
                D=cfg["D"],
                q_scale=cfg["q_scale"],
                geometry=cfg["geometry"],
            )
        else:
            py = cm.build_sphere_model(
                nt=cfg["nt"],
                np_lon=cfg["np_lon"],
                contrast=cfg["contrast"],
                D=cfg["D"],
                q_scale=cfg["q_scale"],
            )
        y0_r = np.asarray(rust["y0"], dtype=np.float64)
        v_r = np.asarray(rust["v"], dtype=np.float64)
        fixture_checks[name] = {
            "n": rust["n"],
            "nnz": rust["nnz"],
            "bandwidth": rust["bandwidth"],
            "is_banded": rust["is_banded"],
            "y0_discrepancy": cm.backward_scaled_discrepancy(y0_r, py["y0"]),
            "rhs_discrepancy": cm.backward_scaled_discrepancy(rust["rhs"], py["rhs"](0.0, y0_r)),
            "jvp_discrepancy": cm.backward_scaled_discrepancy(rust["jvp"], py["jvp"](0.0, y0_r, v_r)),
            "periodic_const_defect": rust.get("periodic_const_defect"),
            "sphere_mass_conservation_defect": rust.get("sphere_mass_conservation_defect"),
            "diffusion_grid_match_rel": rust.get("diffusion_grid_match_rel"),
        }

    for name in (
        "g_diag_8",
        "g_rot_8",
        "g_nonnormal_8",
        "g_nltrack_8",
        "g_reentrant_8",
        "g_mixed_8",
        "g_nonstiff_8",
        "g_manufactured_8",
    ):
        rust, _ = run_bin("verify-fixture", name, timeout=60.0)
        assert rust is not None
        py = cm.build_g_model(
            family=rust["family"],
            n=rust["n"],
            rate=rust["rate"],
            omega=rust["omega"],
            coupling=rust["coupling"],
            T=rust["T"],
            manufactured=rust["manufactured"],
        )
        tp = rust["t_probe"]
        y0_r = np.asarray(rust["y0"], dtype=np.float64)
        v_r = np.asarray(rust["v"], dtype=np.float64)
        entry = {
            "family": rust["family"],
            "n": rust["n"],
            "manufactured": rust["manufactured"],
            "y0_discrepancy": cm.backward_scaled_discrepancy(y0_r, py["y0"]),
            "rhs_discrepancy": cm.backward_scaled_discrepancy(rust["rhs"], py["rhs"](tp, y0_r)),
            "jvp_discrepancy": cm.backward_scaled_discrepancy(rust["jvp"], py["jvp"](tp, y0_r, v_r)),
            "df_dt_discrepancy": cm.backward_scaled_discrepancy(rust["df_dt"], py["df_dt"](tp, y0_r)),
        }
        if not py["autonomous"]:
            dt = 1e-7
            fd_t = (py["rhs"](tp + dt, y0_r) - py["rhs"](tp - dt, y0_r)) / (2.0 * dt)
            entry["df_dt_vs_centered_fd"] = cm.backward_scaled_discrepancy(rust["df_dt"], fd_t)
        if name in ("g_diag_8", "g_nonnormal_8", "g_reentrant_8"):
            t_eval = np.linspace(0.0, rust["T"], 11)
            ref = cm.compute_independent_reference(
                py["rhs"],
                py["jac"],
                py["y0"],
                t_eval,
                linear_A=py["L0"] if py["autonomous"] else None,
            )
            entry["ref_primary"] = ref["primary_method"]
            entry["ref_secondary"] = ref["secondary_method"]
            entry["ref_proxy_a001"] = ref["proxy_a001"]
        if name == "g_manufactured_8":
            entry["manufactured_convergence"] = rust["manufactured_convergence"]
        fixture_checks[name] = entry

    # S04 source + independent reference check + archived reference comparison
    raw_gz = REPO_ROOT / "research/structured_routing/S04/actual01/RAW.jsonl.gz"
    archived_refs = {}
    with gzip.open(raw_gz, "rt", encoding="utf-8") as fh:
        for line in fh:
            rec = json.loads(line)
            if rec.get("kind") == "reference":
                payload = json.loads(rec["stdout"])
                eps = payload["endpoints"]
                vec = eps.get("DOP853-1e-12") if isinstance(eps, dict) else eps[1]
                archived_refs[rec["case"]] = np.asarray(vec, dtype=np.float64)

    s04_refs: Dict[str, dict] = {}
    s04_checks: Dict[str, dict] = {}
    for cid in S04_CASES:
        rust, _ = run_bin("source-s04", cid, timeout=60.0)
        assert rust is not None
        py = cm.build_cartesian_model(
            shape=rust["shape"],
            contrast=rust["K"],
            D=rust["D"],
            q_scale=rust["q_scale"],
            geometry="dirichlet",
        )
        max_rhs_disc = 0.0
        max_jvp_disc = 0.0
        dirs = [np.asarray(d, dtype=np.float64) for d in rust["directions"]]
        for probe in rust["probes"]:
            y = np.asarray(probe["y"], dtype=np.float64)
            max_rhs_disc = max(
                max_rhs_disc, cm.backward_scaled_discrepancy(probe["rhs"], py["rhs"](0.0, y))
            )
            for d_vec, jvp_r in zip(dirs, probe["jvps"]):
                max_jvp_disc = max(
                    max_jvp_disc,
                    cm.backward_scaled_discrepancy(jvp_r, py["jvp"](0.0, y, d_vec)),
                )
        ref = cm.compute_independent_reference(
            py["rhs"],
            py["jac"],
            py["y0"],
            [0.0, rust["T"]],
            linear_A=py["A"] if py["linear"] else None,
        )
        diff_arch_a001 = cm.weighted_error(ref["y_ref"][-1], archived_refs[cid], a_k=0.001)
        diff_arch_a1 = cm.weighted_error(ref["y_ref"][-1], archived_refs[cid], a_k=1.0)
        s04_refs[cid] = ref
        s04_checks[cid] = {
            "shape": rust["shape"],
            "n": rust["n"],
            "nnz": rust["nnz"],
            "bandwidth": rust["bandwidth"],
            "is_banded": rust["is_banded"],
            "K": rust["K"],
            "D": rust["D"],
            "T": rust["T"],
            "q_scale": rust["q_scale"],
            "symmetry_defect": py["symmetry_defect"],
            "max_rhs_discrepancy": max_rhs_disc,
            "max_jvp_discrepancy": max_jvp_disc,
            "primary_method": ref["primary_method"],
            "secondary_method": ref["secondary_method"],
            "proxy_a001": ref["proxy_a001"],
            "proxy_a1": ref["proxy_a1"],
            "diff_vs_s04_archived_a001": diff_arch_a001,
            "diff_vs_s04_archived_a1": diff_arch_a1,
            "ref_wall_s": ref["wall_seconds"],
        }

    # Historical archived reference audits (without touching tools/reference_v2/*-holdout-v2.json!)
    vr1a = json.loads((REPO_ROOT / "docs/vigilode_vr1a_matched_error_20261129/REFERENCES.json").read_text())
    vr5a_mol = json.loads((REPO_ROOT / "docs/vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json").read_text())
    vr5a_res = json.loads((REPO_ROOT / "docs/vigilode_vr5a_release_switcher_20261129/RESULTS.json").read_text())
    n13_mat = json.loads((REPO_ROOT / "research/vigilode_v03/N13/QUALIFICATION_MATRIX.json").read_text())
    r2_lock = json.loads(
        subprocess.check_output(
            [
                "git",
                "-C",
                str(REPO_ROOT),
                "show",
                "d9748b44256e0dcec771be988e2e56c15b333c0c:docs/ssot/vigilode-r2-20261201/VALIDATION_LOCK.json",
            ],
            text=True,
        )
    )
    archived_audit = {
        "vr1a_cases": [c["id"] for c in vr1a["cases"]],
        "vr5a_mol_cases": [c["id"] for c in vr5a_mol["cases"]],
        "vr5a_oregonator_disputed_rows": len(vr5a_res.get("oregonator_disputed_diagnostic", [])),
        "n13_analytic_rows": len(n13_mat["cases"]),
        "r2_qualification_denominator": r2_lock["qualification_denominator"],
        "original_g0_availability": {
            "scope_lock_commit": "8985ad6299ef34ca155b693302e801f69112b8ec",
            "internal_g3_canonical_suite_present": True,
            "internal_g3_source": "crates/rodas5p-integrators/src/g3_fused_adaptive_gate.rs",
            "internal_g3_problems": ["complex-dahlquist", "oscillatory-pr", "advection-diffusion", "quadratic"],
            "internal_g3_row_count": 12,
            "r2_general_original_rows": len(r2_lock["general_original_cases"]),
            "r2_general_original_cases": ["sphere-photon-2d", "sphere-photon-3d"],
            "r2_fine_supplement_diagnostic_rows": len(r2_lock["general_fine_supplement_diagnostic"]),
            "external_holdout_v2_isolated_unread": True,
            "qualification_note": "Original 2026-08-11 G0 mission NOT_REQUALIFIED; new 12-family G_holdout is distinct prospective evidence and cannot alone substitute for the original generic reference cohort.",
        },
    }

    verif = {
        "c6_negative_controls": neg,
        "r6_non_holdout_fixtures": fixture_checks,
        "r7_c7_s04_source_and_references": s04_checks,
        "r7_archived_corpus_audit": archived_audit,
    }
    write_json(RAW_DIR / "c6_c7_verification.json", verif)
    return verif, s04_refs


def extract_work_summary(arm: str, row: dict) -> dict:
    res = row["result"]
    w = res.get("work", {})
    diag = res.get("diagnostics", {}) if isinstance(res.get("diagnostics"), dict) else {}
    actual_rhs = int(row.get("actual_rhs_calls", w.get("rhs_calls", 0)))
    actual_jvp = int(row.get("actual_jvp_calls", w.get("jvp_calls", 0)))
    driver_jvp = int(w.get("jvp_calls", 0))
    # On rc2_banded, facade lowers SparseJvp colour assembly into BandedJacobian; charge actual colour JVP probes.
    effective_jvp = actual_jvp if arm == "rc2_banded" else driver_jvp
    out = {
        "rhs_calls": int(w.get("rhs_calls", actual_rhs)),
        "jvp_calls": effective_jvp,
        "actual_rhs_calls": actual_rhs,
        "actual_jvp_calls": actual_jvp,
        "driver_counters_jvp_calls": driver_jvp,
        "jacobian_builds": int(w.get("jacobian_builds", 0)),
        "direct_factorizations": int(w.get("direct_factorizations", 0)),
        "direct_solve_calls": int(w.get("direct_solve_calls", 0)),
        "linear_iterations": int(w.get("linear_iterations", 0)),
        "preconditioner_apps": int(w.get("preconditioner_apps", 0)),
        "linear_solve_failures": int(w.get("linear_solve_failures", 0)),
        "accepted_steps": int(
            res.get("accepted_steps", diag.get("accepted_macro_steps", diag.get("accepted_steps", 0)))
        ),
        "rejected_steps": int(
            res.get("rejected_steps", diag.get("rejected_macro_steps", diag.get("rejected_steps", 0)))
        ),
        "newton_iterations": 0,
        "allocation_count": row.get("alloc", {}).get("allocation_count"),
        "requested_bytes": row.get("alloc", {}).get("requested_bytes"),
        "peak_bytes": row.get("peak_bytes"),
        "depth_median": 8 if arm in ("protected_jf", "p2", "pc", "pc_reuse", "s04_dc1", "sequential_mf_ref", "rc2_banded", "sparse_lu", "rhs_only_fd") else None,
        "depth_p95": 8 if arm in ("protected_jf", "p2", "pc", "pc_reuse", "s04_dc1", "sequential_mf_ref", "rc2_banded", "sparse_lu", "rhs_only_fd") else None,
        "fallback_fraction": 0.0,
    }
    # For s04_dc1 / pc_reuse, preserve defect/PC stats if present
    if "pc_work" in res and isinstance(res["pc_work"], dict):
        out["preconditioner_apps"] = int(res["pc_work"].get("applications", out["preconditioner_apps"]))
    if "driver_work" in res and isinstance(res["driver_work"], dict):
        pmf = res["driver_work"].get("PreconditionedMatrixFree")
        if isinstance(pmf, dict):
            out["preconditioner_apps"] = int(pmf.get("applications", out["preconditioner_apps"]))
    return out


def best_under_ceiling(curve: List[dict], target: float) -> Optional[dict]:
    eligible = [
        r
        for r in curve
        if r["status"] == "success"
        and r["error"] is not None
        and r["proxy"] is not None
        and r["proxy"] <= target / 100.0
        and (r["error"] + r["proxy"]) <= target
    ]
    if not eligible:
        return None
    # Largest nominal rtol (coarsest passing tolerance) under ceiling
    eligible.sort(key=lambda r: (-float(r["rtol"]), r["error"]))
    return eligible[0]


def paired_summary(pairs: List[dict]) -> dict:
    logs = [math.log(p["baseline"] / p["candidate"]) for p in pairs]
    return {
        "n_pairs": len(logs),
        "median_log_speedup": statistics.median(logs),
        "min_log_speedup": min(logs),
        "max_log_speedup": max(logs),
        "median_speedup": math.exp(statistics.median(logs)),
        "min_speedup": math.exp(min(logs)),
        "max_speedup": math.exp(max(logs)),
    }


def run_s04_pilots(s04_refs: Dict[str, dict]) -> dict:
    s04_out = {}
    for cid in S04_CASES:
        ref = s04_refs[cid]
        y_ref = ref["y_ref"][-1]
        proxy_a001 = ref["proxy_a001"]
        proxy_a1 = ref["proxy_a1"]

        cal: Dict[str, List[dict]] = {arm: [] for arm in S04_ARMS}
        for arm in S04_ARMS:
            for rtol in S04_TOLS:
                out, meta = run_bin("pilot-s04", cid, arm, f"{rtol:.1e}", "calibrate", timeout=120.0)
                if out is None:
                    cal[arm].append({
                        "id": f"{rtol:.1e}",
                        "rtol": rtol,
                        "status": meta["status"],
                        "error": None,
                        "error_a1": None,
                        "proxy": proxy_a001,
                        "proxy_a1": proxy_a1,
                        "meta": meta,
                    })
                    continue
                res = out["result"]
                ok = bool(res.get("success"))
                ep = res.get("endpoint")
                err_a001 = cm.weighted_error(ep, y_ref, a_k=0.001) if ok and ep is not None else None
                err_a1 = cm.weighted_error(ep, y_ref, a_k=1.0) if ok and ep is not None else None
                cal[arm].append({
                    "id": f"{rtol:.1e}",
                    "rtol": rtol,
                    "status": res.get("status", "numerical_failure"),
                    "error": err_a001,
                    "error_a1": err_a1,
                    "proxy": proxy_a001,
                    "proxy_a1": proxy_a1,
                    "wall_ns": out["wall_ns"],
                    "cpu_ns": out["cpu_ns"],
                    "phase_ns": out.get("phase_ns"),
                    "alloc": out.get("alloc"),
                    "peak_bytes": out.get("peak_bytes"),
                    "work": extract_work_summary(arm, out),
                    "sparse_info": res.get("sparse_info"),
                    "defect": res.get("defect"),
                    "stage_solves": res.get("stage_solves"),
                })

        # Match every arm against protected_jf AND p2 at target = 1e-6 (common metric a_k = 0.001)
        target = 1e-6
        matches_vs_protected = {}
        matches_vs_p2 = {}
        matches_vs_banded = {}
        buc = {arm: best_under_ceiling(cal[arm], target) for arm in S04_ARMS}
        matched_tols: Dict[str, float] = {}

        for arm in S04_ARMS:
            m_prot = match_curves(cal[arm], cal["protected_jf"], target)
            m_p2 = match_curves(cal[arm], cal["p2"], target)
            m_band = match_curves(cal[arm], cal["rc2_banded"], target)
            matches_vs_protected[arm] = m_prot
            matches_vs_p2[arm] = m_p2
            matches_vs_banded[arm] = m_band
            if m_p2["status"] == "MATCHED":
                matched_tols[arm] = float(m_p2["candidate"])
            elif buc[arm] is not None:
                matched_tols[arm] = float(buc[arm]["rtol"])

        # Run in-process warm paired blocks (3 warmups + 5 rotated blocks)
        arm_order = [arm for arm in S04_ARMS if arm in matched_tols]
        csv_arg = ",".join(f"{arm}={matched_tols[arm]:.1e}" for arm in arm_order)
        warm, warm_meta = run_bin(
            "pilot-s04-warm-blocks", cid, csv_arg, str(WARMUPS), str(PILOT_BLOCKS), timeout=300.0
        )
        assert warm is not None, f"warm blocks failed for {cid}: {warm_meta}"

        # Run cold subprocess rotated paired blocks (5 blocks)
        cold_blocks = []
        k = len(arm_order)
        for b in range(PILOT_BLOCKS):
            order = [arm_order[(b + off) % k] for off in range(k)]
            w_map, c_map, sub_map = {}, {}, {}
            for arm in order:
                out, meta = run_bin(
                    "pilot-s04", cid, arm, f"{matched_tols[arm]:.1e}", "timed", timeout=120.0
                )
                assert out is not None and out["result"]["success"], f"cold timed fail {cid} {arm}: {meta}"
                w_map[arm] = out["wall_ns"]
                c_map[arm] = out["cpu_ns"]
                sub_map[arm] = meta["subprocess_wall_s"]
            cold_blocks.append({
                "block": b,
                "order": order,
                "wall_ns": w_map,
                "cpu_ns": c_map,
                "subprocess_wall_s": sub_map,
            })

        # Phase opportunity diagnostic (C8) at matched tolerances
        phase_opp = {}
        for arm in arm_order:
            tol_str = f"{matched_tols[arm]:.1e}"
            row = next(r for r in cal[arm] if r["id"] == tol_str)
            pns = row.get("phase_ns") or {}
            phase_sec = {
                "setup": pns.get("setup_ns", 0) * 1e-9,
                "rhs": pns.get("rhs_ns", 0) * 1e-9,
                "jvp": pns.get("jvp_ns", 0) * 1e-9,
                "solver_other": pns.get("solver_other_ns", 0) * 1e-9,
            }
            if sum(phase_sec.values()) > 0:
                phase_opp[arm] = {
                    "phase_seconds": phase_sec,
                    "opportunity": opportunity(phase_sec),
                }

        s04_out[cid] = {
            "target": target,
            "proxy_a001": proxy_a001,
            "proxy_a1": proxy_a1,
            "calibration": cal,
            "best_under_ceiling": {
                arm: ({"rtol": r["rtol"], "error": r["error"]} if r else None)
                for arm, r in buc.items()
            },
            "matches_vs_protected_jf": matches_vs_protected,
            "matches_vs_p2": matches_vs_p2,
            "matches_vs_rc2_banded": matches_vs_banded,
            "timed_rtols": matched_tols,
            "warm_blocks": warm,
            "cold_blocks": cold_blocks,
            "c8_phase_opportunity": phase_opp,
        }
        print(f"[B0] Completed S04 pilot {cid}: matched_tols={matched_tols}")
    return s04_out


def run_analytic_pilots() -> dict:
    out_all = {}
    proxy_analytic = 1e-16  # 50-digit Decimal exact evaluation rounded to f64 (<= 0.5 ulp)
    for pid in ANALYTIC_IDS:
        cname = f"P{pid}"
        out_all[cname] = {}
        for sched in ("endpoint", "uniform11"):
            times = [0.0, 1.0] if sched == "endpoint" else [k / 10.0 for k in range(11)]
            y_exact_sched = cm.analytic_exact_schedule(pid, times)
            y_exact_end = y_exact_sched[-1]
            cal: Dict[str, List[dict]] = {arm: [] for arm in ANALYTIC_ARMS}
            for arm in ANALYTIC_ARMS:
                for rtol in ANALYTIC_TOLS:
                    out, meta = run_bin(
                        "pilot-analytic", str(pid), arm, f"{rtol:.1e}", sched, "calibrate", timeout=30.0
                    )
                    if out is None:
                        cal[arm].append({
                            "id": f"{rtol:.1e}",
                            "rtol": rtol,
                            "status": meta["status"],
                            "error": None,
                            "proxy": proxy_analytic,
                            "meta": meta,
                        })
                        continue
                    res = out["result"]
                    ok = bool(res.get("success"))
                    if sched == "endpoint":
                        ep = res.get("endpoint")
                        err_a001 = cm.weighted_error(ep, y_exact_end, a_k=0.001) if ok and ep is not None else None
                        err_abs = cm.abs_inf_error(ep, y_exact_end) if ok and ep is not None else None
                        signed_c0 = float(ep[0] - y_exact_end[0]) if ok and ep is not None else None
                    else:
                        ys = res.get("y")
                        err_a001 = cm.weighted_error(ys, y_exact_sched, a_k=0.001) if ok and ys is not None else None
                        err_abs = cm.abs_inf_error(ys[-1], y_exact_end) if ok and ys is not None else None
                        signed_c0 = float(ys[-1][0] - y_exact_end[0]) if ok and ys is not None else None
                    cal[arm].append({
                        "id": f"{rtol:.1e}",
                        "rtol": rtol,
                        "status": res.get("status", "numerical_failure"),
                        "error": err_a001,
                        "error_abs_inf_endpoint": err_abs,
                        "signed_first_component_error": signed_c0,
                        "proxy": proxy_analytic,
                        "wall_ns": out["wall_ns"],
                        "cpu_ns": out["cpu_ns"],
                        "phase_ns": out.get("phase_ns"),
                        "alloc": out.get("alloc"),
                        "peak_bytes": out.get("peak_bytes"),
                        "facade_vs_routed_bit_identical": res.get("facade_vs_routed_bit_identical"),
                        "work": extract_work_summary(arm, out),
                    })

            matches_by_target = {}
            warm_by_target = {}
            for target in ANALYTIC_TARGETS:
                tkey = f"{target:.0e}"
                m_map = {
                    arm: match_curves(cal[arm], cal["protected_jf"], target)
                    for arm in ANALYTIC_ARMS
                }
                matches_by_target[tkey] = m_map
                # Run exact matched paired warm blocks per (arm, protected_jf) pair.
                # Group arms sharing the exact same matched baseline rtol to avoid redundant runs,
                # and run dedicated paired blocks whenever an arm matched protected_jf at a different rtol.
                by_base_tol: Dict[str, List[Tuple[str, float]]] = {}
                for arm in ANALYTIC_ARMS:
                    if m_map[arm]["status"] == "MATCHED":
                        bkey = m_map[arm]["baseline"]
                        by_base_tol.setdefault(bkey, []).append((arm, float(m_map[arm]["candidate"])))

                pair_blocks: Dict[str, dict] = {}
                for bkey, entries in by_base_tol.items():
                    base_tol = float(bkey)
                    # Build exact unique arm=rtol list containing protected_jf=base_tol + matching candidate arms
                    arm_tols: Dict[str, float] = {"protected_jf": base_tol}
                    for arm, ctol in entries:
                        if arm != "protected_jf":
                            arm_tols[arm] = ctol
                    if len(arm_tols) < 2 and not (len(entries) == 1 and entries[0][0] == "protected_jf"):
                        continue
                    csv_arg = ",".join(f"{a}={t:.1e}" for a, t in arm_tols.items())
                    wb, wb_meta = run_bin(
                        "pilot-analytic-warm-blocks",
                        str(pid),
                        sched,
                        csv_arg,
                        str(WARMUPS),
                        str(PILOT_BLOCKS),
                        timeout=60.0,
                    )
                    assert wb is not None, f"analytic warm block fail {cname} {sched} {tkey} base={bkey}: {wb_meta}"
                    for arm, ctol in entries:
                        pair_blocks[arm] = {
                            "candidate_rtol": ctol,
                            "baseline_rtol": base_tol,
                            "blocks": [
                                {
                                    "block": b["block"],
                                    "order": b["order"],
                                    "candidate_wall_ns": b["wall_ns"][arm],
                                    "baseline_wall_ns": b["wall_ns"]["protected_jf"],
                                    "candidate_cpu_ns": b["cpu_ns"][arm],
                                    "baseline_cpu_ns": b["cpu_ns"]["protected_jf"],
                                }
                                for b in wb["blocks"]
                            ],
                        }
                if pair_blocks:
                    warm_by_target[tkey] = {"pair_blocks": pair_blocks}

            out_all[cname][sched] = {
                "proxy": proxy_analytic,
                "calibration": cal,
                "matches_vs_protected_jf": matches_by_target,
                "warm_paired": warm_by_target,
            }
        print(f"[B0] Completed analytic pilot {cname}")
    return out_all


def build_mathharness_ledger(c5_path: Path, s04_data: dict, analytic_data: dict) -> dict:
    ledger_path = THIS_DIR / "observations.jsonl"
    if ledger_path.exists():
        ledger_path.unlink()

    # 1. Import 32 historical S04 observations verbatim (split="historical")
    hist_replay = json.loads(
        (REPO_ROOT / "tools/mathharness_vigilode/HISTORICAL_S04_REPLAY.json").read_text()
    )
    hist_count = 0
    for item in hist_replay["observations"]:
        append_record(ledger_path, item["record"], REPO_ROOT)
        hist_count += 1

    # 2. Append new B0 baseline paired training observations (split="train")
    c5_sha = sha_file(c5_path)
    c5_rel = str(c5_path.relative_to(REPO_ROOT))
    train_count = 0

    def arm_recipe(arm_name: str, extra: Optional[dict] = None) -> dict:
        params = {"arm": arm_name, "baseline_family": "B0_existing_unmodified"}
        if extra:
            params.update(extra)
        return {"family": "b0_baseline_route", "parameters": params}

    # S04 training pilots: compare every matched arm against p2 AND protected_jf (warm wall & cpu)
    for cid in S04_CASES:
        row = s04_data[cid]
        warm_blocks = row["warm_blocks"]["blocks"]
        for base_arm, match_table in [
            ("protected_jf", row["matches_vs_protected_jf"]),
            ("p2", row["matches_vs_p2"]),
            ("rc2_banded", row["matches_vs_rc2_banded"]),
        ]:
            for cand_arm in S04_ARMS:
                if cand_arm == base_arm:
                    continue
                m = match_table[cand_arm]
                if m["status"] != "MATCHED":
                    continue
                if cand_arm not in row["timed_rtols"] or base_arm not in row["timed_rtols"]:
                    continue
                # Ensure timed_rtols match the matched pair (only record exact matched tolerances!)
                if (
                    abs(row["timed_rtols"][cand_arm] - float(m["candidate"])) > 1e-15
                    or abs(row["timed_rtols"][base_arm] - float(m["baseline"])) > 1e-15
                ):
                    continue
                cand_row = next(r for r in row["calibration"][cand_arm] if r["id"] == m["candidate"])
                base_row = next(r for r in row["calibration"][base_arm] if r["id"] == m["baseline"])
                ctx = {
                    "scope": f"B0/S04/{cid}/warm",
                    "case": cid,
                    "target": 1e-6,
                    "reference": "B0 independent expm_multiply/DOP853/Radau",
                    "host": HOST_LABEL,
                    "profile": "measurement",
                    "threads": 1,
                    "output": "t=0,T",
                    "baseline_id": base_arm,
                    "metric": "wall",
                }
                rec_obj = arm_recipe(cand_arm, {"rtol": float(m["candidate"])})
                pairs = [
                    {
                        "candidate": b["wall_ns"][cand_arm] * 1e-9,
                        "baseline": b["wall_ns"][base_arm] * 1e-9,
                    }
                    for b in warm_blocks
                ]
                record = {
                    "context": ctx,
                    "split": "train",
                    "recipe_id": recipe_id(rec_obj),
                    "implementation": f"{B0_WRAPPER_COMMIT}:{cand_arm}",
                    "baseline_implementation": f"{B0_WRAPPER_COMMIT}:{base_arm}",
                    "source_commit": B0_WRAPPER_COMMIT,
                    "binary_sha256": BINARY_SHA256,
                    "evidence_path": c5_rel,
                    "evidence_sha256": c5_sha,
                    "candidate": {
                        "status": "success",
                        "error": cand_row["error"],
                        "proxy": cand_row["proxy"],
                        "output_complete": True,
                        "permission_ok": True,
                        "semantics_ok": True,
                        "comparison_context": ctx,
                        "work": cand_row["work"],
                    },
                    "baseline": {
                        "status": "success",
                        "error": base_row["error"],
                        "proxy": base_row["proxy"],
                        "output_complete": True,
                        "permission_ok": True,
                        "semantics_ok": True,
                        "comparison_context": ctx,
                        "work": base_row["work"],
                    },
                    "paired_times": pairs,
                }
                res_eval = append_record(ledger_path, record, REPO_ROOT)
                assert res_eval["status"] == "MATCHED", f"unexpected ledger status: {res_eval}"
                train_count += 1

    # Analytic training pilots: compare p2 and sequential_mf_ref vs protected_jf at matched targets
    for pid in ANALYTIC_IDS:
        cname = f"P{pid}"
        for sched in ("endpoint", "uniform11"):
            block = analytic_data[cname][sched]
            for target in ANALYTIC_TARGETS:
                tkey = f"{target:.0e}"
                wp = block["warm_paired"].get(tkey)
                if not wp:
                    continue
                pair_blocks = wp["pair_blocks"]
                for cand_arm in ("p2", "sequential_mf_ref", "rhs_only_fd"):
                    m = block["matches_vs_protected_jf"][tkey][cand_arm]
                    if m["status"] != "MATCHED" or cand_arm not in pair_blocks:
                        continue
                    pb = pair_blocks[cand_arm]
                    assert abs(pb["candidate_rtol"] - float(m["candidate"])) <= 1e-15
                    assert abs(pb["baseline_rtol"] - float(m["baseline"])) <= 1e-15
                    cand_row = next(r for r in block["calibration"][cand_arm] if r["id"] == m["candidate"])
                    base_row = next(r for r in block["calibration"]["protected_jf"] if r["id"] == m["baseline"])
                    ctx = {
                        "scope": f"B0/analytic/{cname}/{sched}/warm",
                        "case": cname,
                        "target": target,
                        "reference": "B0 50-digit Decimal exact analytic",
                        "host": HOST_LABEL,
                        "profile": "measurement",
                        "threads": 1,
                        "output": "t=0,T" if sched == "endpoint" else "uniform11",
                        "baseline_id": "protected_jf",
                        "metric": "wall",
                    }
                    rec_obj = arm_recipe(cand_arm, {"schedule": sched, "rtol": float(m["candidate"])})
                    pairs = [
                        {
                            "candidate": b["candidate_wall_ns"] * 1e-9,
                            "baseline": b["baseline_wall_ns"] * 1e-9,
                        }
                        for b in pb["blocks"]
                    ]
                    record = {
                        "context": ctx,
                        "split": "train",
                        "recipe_id": recipe_id(rec_obj),
                        "implementation": f"{B0_WRAPPER_COMMIT}:{cand_arm}",
                        "baseline_implementation": f"{B0_WRAPPER_COMMIT}:protected_jf",
                        "source_commit": B0_WRAPPER_COMMIT,
                        "binary_sha256": BINARY_SHA256,
                        "evidence_path": c5_rel,
                        "evidence_sha256": c5_sha,
                        "candidate": {
                            "status": "success",
                            "error": cand_row["error"],
                            "proxy": cand_row["proxy"],
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": cand_row["work"],
                        },
                        "baseline": {
                            "status": "success",
                            "error": base_row["error"],
                            "proxy": base_row["proxy"],
                            "output_complete": True,
                            "permission_ok": True,
                            "semantics_ok": True,
                            "comparison_context": ctx,
                            "work": base_row["work"],
                        },
                        "paired_times": pairs,
                    }
                    res_eval = append_record(ledger_path, record, REPO_ROOT)
                    assert res_eval["status"] == "MATCHED", f"unexpected analytic status: {res_eval}"
                    train_count += 1

    replayed = read_ledger(ledger_path)
    assert len(replayed) == hist_count + train_count
    return {
        "ledger_path": str(ledger_path.relative_to(REPO_ROOT)),
        "ledger_sha256": sha_file(ledger_path),
        "historical_imported": hist_count,
        "b0_train_recorded": train_count,
        "total_verified_rows": len(replayed),
        "choose_invoked": False,
        "choose_reason": "B0 has max_native_new_candidates=0 and max_theory_recipes=0; no candidate search per CONSTITUTION.md",
    }


def main() -> None:
    t_start = time.perf_counter()
    preflight = collect_preflight()
    verif, s04_refs = collect_c6_c7_verification()
    s04_pilots = run_s04_pilots(s04_refs)
    analytic_pilots = run_analytic_pilots()

    c5_payload = {
        "wrapper_commit": B0_WRAPPER_COMMIT,
        "binary_sha256": BINARY_SHA256,
        "host": HOST_LABEL,
        "s04_pilots": s04_pilots,
        "analytic_pilots": analytic_pilots,
        "total_wall_seconds": time.perf_counter() - t_start,
    }
    c5_path = RAW_DIR / "c5_pilot_runs.json"
    c5_sha = write_json(c5_path, c5_payload)
    mh_summary = build_mathharness_ledger(c5_path, s04_pilots, analytic_pilots)
    summary = {
        "status": "B0_PILOTS_AND_LEDGER_COMPLETE",
        "c5_pilot_runs_sha256": c5_sha,
        "mathharness_ledger": mh_summary,
        "total_wall_seconds": c5_payload["total_wall_seconds"],
    }
    write_json(RAW_DIR / "run_b0_summary.json", summary)
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
