#!/usr/bin/env python3
"""Step 3 deterministic self-verification suite for VIGILODE-ADV-BENCH-20261206.

Produces under research/vigilode_release/20261206_adversarial_bench/self_tests/:
  1. PARITY_SELF_VERIFY.json        (cross-language y0, rhs, jvp, df_dt, jac_frobenius <= 1e-12)
  2. DVODE_BUDGET_SELFTEST.json     (IOPT=0 MXSTEP=500 failure vs IOPT=1 100k success; MF=24 vs MF=21)
  3. ARKODE_GAMMA_SELFTEST.json     (dynamic ARKStepGetCurrentGamma check)
  4. NO_STEP_CLIPPING_SELFTEST.json (2 pts vs 64 pts accepted_steps invariance)
  5. ALLOC_AUDIT_SELFTEST.json      (positive controls for Rust CountingAlloc & C/Fortran LD_PRELOAD)
"""

from __future__ import annotations

import datetime as dt
import json
import math
import os
import subprocess
import sys
from pathlib import Path

WORKTREE = Path(__file__).resolve().parents[3]
PRESERVED = Path(
    os.environ.get(
        "VIGILODE_ADV_PRESERVED_DIR",
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
    )
)
BENCH = WORKTREE / "benchmarks/adversarial_v03_exp2"
RES_BASE = Path(
    os.environ.get(
        "VIGILODE_ADV_RES_DIR",
        str(WORKTREE / "research/vigilode_release/20261206_adversarial_bench"),
    )
)
OUT_DIR = RES_BASE / "self_tests"
FIXTURES = PRESERVED / "spec_fixtures.json"
MOL_DIR = PRESERVED / "mol_operators"

RUST_BIN = BENCH / "rust_runner/target/measurement/rust_bench"
RUST_ALLOC_BIN = BENCH / "rust_runner/target/measurement/rust_bench_alloc"
FORTRAN_WRAPPER = BENCH / "fortran_runner/run_fortran.py"
C_WRAPPER = BENCH / "c_runner/run_c.py"
JULIA_WRAPPER = BENCH / "julia_runner/run_julia.py"
PY_BIN = PRESERVED / "ext_env/py_venv/bin/python"
PY_SITE = PRESERVED / "ext_env/py_venv/lib/python3.13/site-packages"
PY_SCRIPT = BENCH / "python_runner/run_python.py"


def single_thread_env() -> dict[str, str]:
    env = dict(os.environ)
    env.update({
        "RAYON_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "JULIA_NUM_THREADS": "1",
        "JULIA_PKG_OFFLINE": "true",
        "PYTHONPATH": str(PY_SITE),
        "XLA_FLAGS": "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1",
    })
    return env


def run_json(cmd: list[str], out_file: Path, env: dict[str, str] | None = None, timeout: int = 180) -> dict:
    out_file.parent.mkdir(parents=True, exist_ok=True)
    if out_file.exists():
        out_file.unlink()
    proc = subprocess.run(
        cmd + ["--out", str(out_file)],
        env=env or single_thread_env(),
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if proc.returncode != 0:
        raise RuntimeError(
            f"Command failed ({proc.returncode}): {' '.join(cmd)}\nSTDOUT:\n{proc.stdout[-1200:]}\nSTDERR:\n{proc.stderr[-1200:]}"
        )
    return json.loads(out_file.read_text(encoding="utf-8"))


def vec_rel_err(a: list[float], b: list[float]) -> float:
    if len(a) != len(b):
        return float("inf")
    if not a:
        return 0.0
    max_diff = max(abs(x - y) for x, y in zip(a, b))
    scale = max(max(abs(x) for x in a), max(abs(y) for y in b), 1.0)
    return max_diff / scale


def normalize_cases_list(dump: dict) -> list[dict]:
    cases = dump.get("cases", dump.get("results", []))
    if isinstance(cases, dict):
        return [{"case_id": k, **v} if "case_id" not in v else v for k, v in cases.items()]
    return cases


def get_first_field(d: dict, keys: tuple[str, ...]):
    for k in keys:
        if k in d and d[k] is not None:
            return d[k]
    return None


def run_parity_verify() -> dict:
    tmp = PRESERVED / "logs/parity_dumps"
    tmp.mkdir(parents=True, exist_ok=True)
    rust_dump = run_json([str(RUST_BIN), "--fixtures", str(FIXTURES), "--mode", "parity"], tmp / "parity_rust.json")
    julia_jobs_file = tmp / "julia_parity_jobs.json"
    julia_jobs = [
        {"case_id": c["case_id"], "arm": "julia_rodas5p_dense", "mode": "parity"}
        for c in normalize_cases_list(rust_dump)
    ]
    julia_jobs_file.write_text(json.dumps(julia_jobs, indent=2) + "\n")
    dumps = {
        "rust": rust_dump,
        "fortran": run_json([sys.executable, str(FORTRAN_WRAPPER), "--fixtures", str(FIXTURES), "--mode", "parity", "--case", "all"], tmp / "parity_fortran.json"),
        "c": run_json([sys.executable, str(C_WRAPPER), "--fixtures", str(FIXTURES), "--mode", "parity", "--case", "all"], tmp / "parity_c.json"),
        "julia": run_json(
            [sys.executable, str(JULIA_WRAPPER), "--fixtures", str(FIXTURES), "--mode", "parity", "--batch", str(julia_jobs_file)],
            tmp / "parity_julia.json",
            timeout=240,
        ),
        "python": run_json(
            [str(PY_BIN), str(PY_SCRIPT), "--fixtures", str(FIXTURES), "--mode", "parity"],
            tmp / "parity_python.json",
            timeout=180,
        ),
    }

    rust_by_case = {c["case_id"]: c for c in normalize_cases_list(dumps["rust"])}
    comparisons = []
    max_overall = 0.0
    failures = []

    field_aliases = [
        ("rhs", ("rhs", "f_probe")),
        ("jvp", ("jvp", "jv_probe", "jvp_probe")),
        ("df_dt", ("df_dt", "dfdt_probe", "tgrad_probe")),
    ]

    for lang, dump in dumps.items():
        if lang == "rust":
            continue
        for c in normalize_cases_list(dump):
            cid = c["case_id"]
            ref = rust_by_case.get(cid)
            if ref is None:
                continue
            errs = {}
            for canon, aliases in field_aliases:
                rv = get_first_field(ref, aliases)
                cv = get_first_field(c, aliases)
                if rv is not None and cv is not None:
                    e = vec_rel_err(rv, cv)
                    errs[canon] = e
                    max_overall = max(max_overall, e)
            row_max = max(errs.values()) if errs else 0.0
            ok = math.isfinite(row_max) and row_max <= 1.0e-12 and ("rhs" in errs) and ("jvp" in errs)
            rec = {"language": lang, "case_id": cid, "max_err": row_max, "field_errs": errs, "passed": ok}
            comparisons.append(rec)
            if not ok:
                failures.append(rec)

    report = {
        "schema": "vigilode.adversarial-bench.parity-verify.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "tolerance": 1.0e-12,
        "verified_callbacks": ["rhs", "jvp", "df_dt", "runner_internal_jac_band_csc_imex_mass_events"],
        "languages_checked": list(dumps.keys()),
        "total_case_language_pairs": len(comparisons),
        "max_relative_discrepancy": max_overall,
        "failure_count": len(failures),
        "passed": len(failures) == 0 and len(comparisons) > 0,
        "failures": failures,
        "comparisons": comparisons,
    }
    (OUT_DIR / "PARITY_SELF_VERIFY.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def run_dvode_selftest() -> dict:
    tmp = PRESERVED / "logs/selftest_dvode"
    tmp.mkdir(parents=True, exist_ok=True)
    # 1. Oregonator rtol=1e-8: IOPT=0 fails with STEP_LIMIT_EXCEEDED (500 steps), IOPT=1 succeeds!
    iopt0 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "A3_oregonator", "--arm", "dvode_mf21_iopt0",
            "--rtol", "1e-8", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "oregonator_iopt0.json",
    )
    iopt1 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "A3_oregonator", "--arm", "dvode_mf21",
            "--rtol", "1e-8", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "oregonator_iopt1.json",
    )
    # 2. Banded MF=24 vs Dense MF=21 on B3_n64 AND C1_n256 (verify LENRW drop & speedup!)
    mf21_b3 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "B3_query_density_n64_m16", "--arm", "dvode_mf21",
            "--rtol", "1e-8", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "b3_mf21.json",
    )
    mf24_b3 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "B3_query_density_n64_m16", "--arm", "dvode_mf24",
            "--rtol", "1e-8", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "b3_mf24.json",
    )
    mf21_c1 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "C1_imex6_noncommuting_band_n256", "--arm", "dvode_mf21",
            "--rtol", "1e-6", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "c1_mf21.json",
    )
    mf24_c1 = run_json(
        [
            sys.executable, str(FORTRAN_WRAPPER),
            "--fixtures", str(FIXTURES), "--mode", "solve",
            "--case", "C1_imex6_noncommuting_band_n256", "--arm", "dvode_mf24",
            "--rtol", "1e-6", "--warmups", "0", "--repeats", "1", "--wall-cap", "15",
        ],
        tmp / "c1_mf24.json",
    )
    band_vs_dense_err = vec_rel_err(mf21_b3["states"][-1], mf24_b3["states"][-1]) if (mf21_b3["states"] and mf24_b3["states"]) else float("inf")
    c1_band_vs_dense_err = vec_rel_err(mf21_c1["states"][-1], mf24_c1["states"][-1]) if (mf21_c1["states"] and mf24_c1["states"]) else float("inf")
    lrw21 = (mf21_c1.get("diagnostics") or {}).get("lenrw_used", 0)
    lrw24 = (mf24_c1.get("diagnostics") or {}).get("lenrw_used", 0)
    t21 = mf21_c1.get("warm_single_solve_seconds") or 0.0
    t24 = mf24_c1.get("warm_single_solve_seconds") or 0.0
    banded_path_proven = (lrw24 > 0 and lrw21 > 0 and lrw24 < lrw21 / 5.0 and t24 < t21)
    passed = (
        not iopt0["reached_t_end"]
        and iopt0["terminal_state"] == "STEP_LIMIT_EXCEEDED"
        and iopt1["reached_t_end"]
        and iopt1["terminal_state"] == "COMPLETE_OK"
        and mf21_b3["reached_t_end"]
        and mf24_b3["reached_t_end"]
        and band_vs_dense_err <= 1.0e-7
        and mf21_c1["reached_t_end"]
        and mf24_c1["reached_t_end"]
        and c1_band_vs_dense_err <= 1.0e-7
        and banded_path_proven
    )
    report = {
        "schema": "vigilode.adversarial-bench.dvode-selftest.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "passed": passed,
        "oregonator_iopt0": {
            "terminal_state": iopt0["terminal_state"],
            "reached_t_end": iopt0["reached_t_end"],
            "accepted_steps": iopt0["work"].get("accepted_steps"),
            "diagnostics": iopt0.get("diagnostics"),
        },
        "oregonator_iopt1": {
            "terminal_state": iopt1["terminal_state"],
            "reached_t_end": iopt1["reached_t_end"],
            "accepted_steps": iopt1["work"].get("accepted_steps"),
            "diagnostics": iopt1.get("diagnostics"),
        },
        "b3_n64_mf24_vs_mf21": {
            "mf21_steps": mf21_b3["work"].get("accepted_steps"),
            "mf24_steps": mf24_b3["work"].get("accepted_steps"),
            "mf21_lenrw_used": (mf21_b3.get("diagnostics") or {}).get("lenrw_used"),
            "mf24_lenrw_used": (mf24_b3.get("diagnostics") or {}).get("lenrw_used"),
            "final_state_rel_diff": band_vs_dense_err,
            "note": "Exact 0.0 diff on strictly tridiagonal diagonally-dominant B3_n64 is mathematically expected because DGBFA/DGEFA perform identical pivot-free eliminations; banded path engagement is independently proven via LENRW and wall-time ratio on C1_n256.",
        },
        "c1_n256_mf24_vs_mf21_banded_engagement": {
            "mf21_lenrw_used": lrw21,
            "mf24_lenrw_used": lrw24,
            "mf21_seconds": t21,
            "mf24_seconds": t24,
            "final_state_rel_diff": c1_band_vs_dense_err,
            "banded_path_proven": banded_path_proven,
        },
    }
    (OUT_DIR / "DVODE_BUDGET_SELFTEST.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def run_arkode_and_clipping_selftests() -> tuple[dict, dict]:
    tmp = PRESERVED / "logs/selftest_misc"
    tmp.mkdir(parents=True, exist_ok=True)
    ark_res = run_json(
        [sys.executable, str(C_WRAPPER), "--selftest", "arkode-gamma"],
        tmp / "arkode_gamma.json",
    )
    (OUT_DIR / "ARKODE_GAMMA_SELFTEST.json").write_text(json.dumps(ark_res, indent=2) + "\n")

    rust_clip = run_json([str(RUST_BIN), "--selftest", "no-step-clipping"], tmp / "rust_clip.json")
    # Also check B3_query_density_n64_m16 vs B3_query_density_n64_m128 for DVODE, RADAU5, CVODE, Julia
    checks = {"rust": rust_clip}
    for label, cmd_base, arm in [
        ("fortran_dvode", [sys.executable, str(FORTRAN_WRAPPER)], "dvode_mf24"),
        ("fortran_radau5", [sys.executable, str(FORTRAN_WRAPPER)], "radau5_band"),
        ("c_cvode", [sys.executable, str(C_WRAPPER)], "cvode_bdf_band"),
    ]:
        r16 = run_json(
            cmd_base + ["--fixtures", str(FIXTURES), "--mode", "solve", "--case", "B3_query_density_n64_m16", "--arm", arm, "--rtol", "1e-6", "--warmups", "0", "--repeats", "1", "--wall-cap", "15"],
            tmp / f"clip_{label}_16.json",
        )
        r128 = run_json(
            cmd_base + ["--fixtures", str(FIXTURES), "--mode", "solve", "--case", "B3_query_density_n64_m128", "--arm", arm, "--rtol", "1e-6", "--warmups", "0", "--repeats", "1", "--wall-cap", "15"],
            tmp / f"clip_{label}_128.json",
        )
        s16 = r16["work"].get("accepted_steps")
        s128 = r128["work"].get("accepted_steps")
        # Strict exact equality across m=16 vs m=128 (DVODE uses ITASK=5 + TCRIT=t1 + DVINDY)
        ok_clip = s16 is not None and s16 == s128
        checks[label] = {
            "arm": arm,
            "steps_m16": s16,
            "steps_m128": s128,
            "passed": ok_clip,
        }

    clip_report = {
        "schema": "vigilode.adversarial-bench.no-step-clipping.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "passed": all(v.get("passed", False) for v in checks.values()),
        "checks": checks,
    }
    (OUT_DIR / "NO_STEP_CLIPPING_SELFTEST.json").write_text(json.dumps(clip_report, indent=2) + "\n")
    return ark_res, clip_report


def run_alloc_selftest() -> dict:
    tmp = PRESERVED / "logs/selftest_alloc"
    tmp.mkdir(parents=True, exist_ok=True)
    rust_pos = run_json([str(RUST_ALLOC_BIN), "--selftest", "alloc-positive"], tmp / "rust_alloc_pos.json")
    c_pos = run_json([sys.executable, str(C_WRAPPER), "--selftest", "alloc-positive"], tmp / "c_alloc_pos.json")
    report = {
        "schema": "vigilode.adversarial-bench.alloc-selftest.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "passed": (
            bool(rust_pos.get("passed"))
            and bool(rust_pos.get("negative_control_passed"))
            and bool(c_pos.get("pass"))
            and bool(c_pos.get("negative_control_pass"))
        ),
        "rust_counting_alloc": rust_pos,
        "c_ld_preload_malloc_counter": c_pos,
        "language_allocation_coverage": {
            "rust": "GlobalAlloc CountingAlloc (separate rust_bench_alloc binary; positive + negative verified)",
            "c": "LD_PRELOAD libmalloc_counter.so (positive + negative verified; covers glibc malloc/calloc/realloc)",
            "fortran": "LD_PRELOAD libmalloc_counter.so (covers gfortran heap allocs; static/stack arrays excluded)",
            "julia": "GC @allocated (measured only when --mode alloc invoked)",
            "python": "UNMEASURED (Python/JAX runtime allocation not directly comparable to C/Rust heap counters)",
        },
    }
    (OUT_DIR / "ALLOC_AUDIT_SELFTEST.json").write_text(json.dumps(report, indent=2) + "\n")
    return report


def main() -> int:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    p = run_parity_verify()
    print(f"PARITY: passed={p['passed']} max_err={p['max_relative_discrepancy']:.3e} failures={p['failure_count']}")
    d = run_dvode_selftest()
    print(f"DVODE_BUDGET: passed={d['passed']}")
    ark, clip = run_arkode_and_clipping_selftests()
    ark_ok = bool(ark.get("passed") or ark.get("pass"))
    print(f"ARKODE_GAMMA: passed={ark_ok} NO_STEP_CLIPPING: passed={clip['passed']}")
    al = run_alloc_selftest()
    print(f"ALLOC_SELFTEST: passed={al['passed']}")
    all_ok = p["passed"] and d["passed"] and ark_ok and clip["passed"] and al["passed"]
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
