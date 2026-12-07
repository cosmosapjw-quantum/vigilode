#!/usr/bin/env python3
"""VIGILODE-ADV-BENCH-20261206 Python Benchmark Runner
(SciPy 1.18.1 + JAX 0.12.1 / Diffrax 0.7.2 x64 JIT).

Strictly captures CLOCK_MONOTONIC at process entry before any scientific library imports.
Enforces single-thread defaults (overridable by caller env for 6T Suite D scaling)
and jax_enable_x64=True before any JAX array creation.
"""

from __future__ import annotations

import os
import time

# Capture process start BEFORE importing numpy/scipy/jax for truthful cold_process_seconds.
PROC_START_NS = time.clock_gettime_ns(time.CLOCK_MONOTONIC)

# Single-thread 1T defaults (use setdefault so explicit caller env e.g. 6T is honored).
os.environ.setdefault("OPENBLAS_NUM_THREADS", "1")
os.environ.setdefault("OMP_NUM_THREADS", "1")
os.environ.setdefault("MKL_NUM_THREADS", "1")
os.environ.setdefault("NUMEXPR_NUM_THREADS", "1")
os.environ.setdefault(
    "XLA_FLAGS",
    "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1",
)

import argparse
import json
import math
import subprocess
import sys
from pathlib import Path
from typing import Any

# Ensure sibling modules in python_runner/ are importable regardless of CWD/PYTHONPATH.
RUNNER_DIR = Path(__file__).resolve().parent
if str(RUNNER_DIR) not in sys.path:
    sys.path.insert(0, str(RUNNER_DIR))

import numpy as np

from common import ALL_ARMS, DIFFRAX_ARMS, SCIPY_ARMS, elapsed_s, mono_ns
from problems import (
    build_jax_c3_fft_operators,
    build_jax_rhs,
    build_numpy_problem,
    ensure_jax,
    load_fixtures,
    load_mol_case,
    resolve_case,
)

REPO_ROOT = Path(__file__).resolve().parents[3]
_PRESERVED_FIXTURES = (
    Path(
        os.environ.get(
            "VIGILODE_ADV_PRESERVED_DIR",
            "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
        )
    )
    / "spec_fixtures.json"
)
_REPO_FIXTURES_XZ = (
    REPO_ROOT
    / "research/vigilode_release/20261206_adversarial_bench/raw_evidence/spec_fixtures.json.xz"
)
DEFAULT_FIXTURES = Path(
    os.environ.get("VIGILODE_ADV_FIXTURES")
    or (str(_PRESERVED_FIXTURES) if _PRESERVED_FIXTURES.exists() else str(_REPO_FIXTURES_XZ))
)


def _write_json_atomic(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + f".tmp.{os.getpid()}")
    text = json.dumps(payload, indent=2, allow_nan=False) + "\n"
    tmp.write_text(text, encoding="utf-8")
    tmp.replace(path)


def _write_jsonl_atomic(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + f".tmp.{os.getpid()}")
    lines = [json.dumps(r, separators=(",", ":"), allow_nan=False) for r in rows]
    tmp.write_text("\n".join(lines) + ("\n" if lines else ""), encoding="utf-8")
    tmp.replace(path)


def _rel_err(a: np.ndarray, b: np.ndarray) -> float:
    a = np.asarray(a, dtype=np.float64)
    b = np.asarray(b, dtype=np.float64)
    denom = np.maximum(1.0 + np.abs(b), 1.0e-30)
    return float(np.max(np.abs(a - b) / denom))


def _l2_rel_err(a: np.ndarray, b: np.ndarray) -> float:
    a = np.asarray(a, dtype=np.float64)
    b = np.asarray(b, dtype=np.float64)
    denom = max(float(np.linalg.norm(b)), 1.0e-30)
    return float(np.linalg.norm(a - b) / denom)


def _banded_matvec(jb: np.ndarray, lband: int, uband: int, v: np.ndarray) -> np.ndarray:
    """Multiply LAPACK/LSODA banded matrix jb[i - j + uband, j] = J[i, j] by vector v."""
    n = v.size
    out = np.zeros(n, dtype=np.float64)
    for j in range(n):
        i_lo = max(0, j - uband)
        i_hi = min(n, j + lband + 1)
        for i in range(i_lo, i_hi):
            out[i] += jb[i - j + uband, j] * v[j]
    return out


def compute_case_parity(case: dict[str, Any], check_jax: bool = True) -> dict[str, Any]:
    prob = build_numpy_problem(case)
    t0 = prob.t0
    y0 = prob.y0
    probe_t = float(case["probe_t"])
    probe_y = np.asarray(case["probe_y"], dtype=np.float64)
    probe_v = np.asarray(case["probe_v"], dtype=np.float64)

    f_y0 = np.asarray(prob.rhs(t0, y0), dtype=np.float64)
    f_probe = np.asarray(prob.rhs(probe_t, probe_y), dtype=np.float64)

    if prob.jac_dense is not None:
        J_probe = np.asarray(prob.jac_dense(probe_t, probe_y), dtype=np.float64)
        jv_probe = J_probe @ probe_v
        jac_kind = "dense"
    elif prob.jac_sparse is not None:
        J_probe = prob.jac_sparse(probe_t, probe_y)
        jv_probe = np.asarray(J_probe @ probe_v, dtype=np.float64)
        jac_kind = "sparse_csc"
    else:
        raise RuntimeError(f"Case {prob.case_id} missing analytic Jacobian")

    self_checks: dict[str, Any] = {}
    all_ok = True

    # 1. Verify banded Jacobian matches sparse Jacobian when both exist
    if prob.jac_banded is not None and prob.lband is not None and prob.uband is not None:
        jb = prob.jac_banded(probe_t, probe_y)
        jv_band = _banded_matvec(jb, prob.lband, prob.uband, probe_v)
        err_band = _rel_err(jv_band, jv_probe)
        self_checks["banded_vs_sparse_jv_rel_err"] = err_band
        if err_band > 1.0e-12:
            all_ok = False

    # 2. Verify IMEX split L + N == f when present
    f_stiff_probe = None
    f_nonstiff_probe = None
    if prob.stiff_rhs is not None and prob.nonstiff_rhs is not None:
        f_stiff_probe = np.asarray(prob.stiff_rhs(probe_t, probe_y), dtype=np.float64)
        f_nonstiff_probe = np.asarray(prob.nonstiff_rhs(probe_t, probe_y), dtype=np.float64)
        err_split = _rel_err(f_stiff_probe + f_nonstiff_probe, f_probe)
        self_checks["imex_split_vs_full_rel_err"] = err_split
        if err_split > 1.0e-12:
            all_ok = False

    # 3. Verify analytic J@v against central finite difference
    eps = 1.0e-7 * max(1.0, float(np.linalg.norm(probe_y)))
    # For ultrascale E5 / small y components, scale step gently
    if prob.case_id == "A8_e5_ultrascale":
        eps = 1.0e-12
    f_plus = np.asarray(prob.rhs(probe_t, probe_y + eps * probe_v), dtype=np.float64)
    f_minus = np.asarray(prob.rhs(probe_t, probe_y - eps * probe_v), dtype=np.float64)
    jv_fd = (f_plus - f_minus) / (2.0 * eps)
    err_fd = _l2_rel_err(jv_probe, jv_fd)
    self_checks["analytic_jv_vs_central_fd_l2_rel_err"] = err_fd

    # 4. Verify NumPy vs JAX x64 RHS and analytic J@v vs exact JAX forward-mode AD jax.jvp!
    if check_jax:
        f_jax = build_jax_rhs(case)
        if f_jax is not None:
            jax, jnp = ensure_jax()
            t_j = jnp.asarray(probe_t, dtype=jnp.float64)
            y_j = jnp.asarray(probe_y, dtype=jnp.float64)
            v_j = jnp.asarray(probe_v, dtype=jnp.float64)
            t0_j = jnp.asarray(t0, dtype=jnp.float64)
            y0_j = jnp.asarray(y0, dtype=jnp.float64)

            fj_y0 = np.asarray(f_jax(t0_j, y0_j, None), dtype=np.float64)
            fj_probe, jv_ad_j = jax.jvp(lambda yy: f_jax(t_j, yy, None), (y_j,), (v_j,))
            fj_probe_np = np.asarray(fj_probe, dtype=np.float64)
            jv_ad_np = np.asarray(jv_ad_j, dtype=np.float64)

            err_jax_y0 = _rel_err(fj_y0, f_y0)
            err_jax_probe = _rel_err(fj_probe_np, f_probe)
            err_jax_jv = _rel_err(jv_ad_np, jv_probe)
            self_checks["numpy_vs_jax_f_y0_rel_err"] = err_jax_y0
            self_checks["numpy_vs_jax_f_probe_rel_err"] = err_jax_probe
            self_checks["analytic_vs_jax_ad_jv_rel_err"] = err_jax_jv
            if max(err_jax_y0, err_jax_probe, err_jax_jv) > 1.0e-12:
                all_ok = False

            # C3 FFT exact operator parity check
            if prob.case_id == "C3_periodic_burgers_react_n256":
                lam_pack, from_phys, to_phys, nonstiff_phys = build_jax_c3_fft_operators(case)
                rt = np.asarray(to_phys(from_phys(y_j)), dtype=np.float64)
                stiff_fft = np.asarray(to_phys(lam_pack * from_phys(y_j)), dtype=np.float64)
                nonstiff_j = np.asarray(nonstiff_phys(t_j, y_j, None), dtype=np.float64)
                err_rt = _rel_err(rt, probe_y)
                err_fft_stiff = _rel_err(stiff_fft, f_stiff_probe)
                err_fft_nonstiff = _rel_err(nonstiff_j, f_nonstiff_probe)
                err_fft_full = _rel_err(stiff_fft + nonstiff_j, f_probe)
                self_checks["c3_fft_roundtrip_rel_err"] = err_rt
                self_checks["c3_fft_vs_fd_stiff_rel_err"] = err_fft_stiff
                self_checks["c3_fft_nonstiff_rel_err"] = err_fft_nonstiff
                self_checks["c3_fft_full_rel_err"] = err_fft_full
                if max(err_rt, err_fft_stiff, err_fft_nonstiff, err_fft_full) > 1.0e-12:
                    all_ok = False

    self_checks["all_pass"] = bool(all_ok)

    entry: dict[str, Any] = {
        "case_id": prob.case_id,
        "suite": prob.suite,
        "kind": prob.kind,
        "n": prob.n,
        "t0": t0,
        "probe_t": probe_t,
        "jac_kind": jac_kind,
        "f_y0": f_y0.tolist(),
        "f_probe": f_probe.tolist(),
        "jv_probe": jv_probe.tolist(),
        "f_y0_l2": float(np.linalg.norm(f_y0)),
        "f_probe_l2": float(np.linalg.norm(f_probe)),
        "jv_probe_l2": float(np.linalg.norm(jv_probe)),
        "self_checks": self_checks,
    }
    if f_stiff_probe is not None and f_nonstiff_probe is not None:
        entry["f_stiff_probe"] = f_stiff_probe.tolist()
        entry["f_nonstiff_probe"] = f_nonstiff_probe.tolist()
    if prob.mass_matrix is not None:
        mv_probe = np.asarray(prob.mass_matrix @ probe_v, dtype=np.float64)
        entry["mv_probe"] = mv_probe.tolist()
    if prob.events is not None:
        entry["events_y0"] = {name: float(fn(t0, y0)) for name, fn in prob.events}
        entry["events_probe"] = {name: float(fn(probe_t, probe_y)) for name, fn in prob.events}
    return entry


def run_parity_mode(
    *,
    fixtures: dict[str, dict[str, Any]],
    case_id: str | None,
    mol_dir: Path | None,
    check_jax: bool = True,
) -> dict[str, Any]:
    if case_id and case_id.lower() != "all":
        case = resolve_case(case_id, fixtures, mol_dir)
        entry = compute_case_parity(case, check_jax=check_jax)
        return {
            "language": "python",
            "mode": "parity",
            **entry,
        }

    # Dump parity for ALL concrete cases in spec_fixtures.json (+ exported MOL cases if --mol-dir given)
    results: dict[str, Any] = {}
    all_pass = True
    for cid, c in fixtures.items():
        if c.get("kind") == "mol_v2_r2_factorial":
            continue
        entry = compute_case_parity(c, check_jax=check_jax)
        results[cid] = entry
        if not entry["self_checks"]["all_pass"]:
            all_pass = False

    if mol_dir is not None and (mol_dir / "index.json").exists():
        mol_ids = json.loads((mol_dir / "index.json").read_text(encoding="utf-8"))
        for mid in mol_ids:
            mc = load_mol_case(mol_dir, mid)
            entry = compute_case_parity(mc, check_jax=check_jax)
            results[mid] = entry
            if not entry["self_checks"]["all_pass"]:
                all_pass = False

    return {
        "language": "python",
        "mode": "parity",
        "cases_checked": len(results),
        "all_self_checks_pass": bool(all_pass),
        "cases": results,
    }


def run_model_cost_mode(
    *,
    fixtures: dict[str, dict[str, Any]],
    case_id: str | None,
    mol_dir: Path | None,
) -> dict[str, Any]:
    import statistics as _stats

    def measure_one(c: dict[str, Any]) -> dict[str, Any]:
        prob = build_numpy_problem(c)
        pt = float(c["probe_t"])
        py = np.asarray(c["probe_y"], dtype=np.float64)
        t0 = time.perf_counter_ns()
        _ = prob.rhs(pt, py)
        one_s = max(1e-8, (time.perf_counter_ns() - t0) * 1e-9)
        iters_rhs = max(10, min(50000, int(0.005 / one_s)))
        for _ in range(2):
            for _ in range(iters_rhs):
                _ = prob.rhs(pt, py)
        rhs_ns = []
        for _ in range(7):
            ts = time.perf_counter_ns()
            for _ in range(iters_rhs):
                _ = prob.rhs(pt, py)
            rhs_ns.append((time.perf_counter_ns() - ts) / float(iters_rhs))

        if prob.jac_banded is not None:
            jfn, jkind = prob.jac_banded, "banded"
        elif prob.jac_dense is not None:
            jfn, jkind = prob.jac_dense, "dense"
        else:
            jfn, jkind = prob.jac_sparse, "sparse_csc"
        t1 = time.perf_counter_ns()
        _ = jfn(pt, py)
        one_j = max(1e-8, (time.perf_counter_ns() - t1) * 1e-9)
        iters_jac = max(10, min(20000, int(0.005 / one_j)))
        for _ in range(2):
            for _ in range(iters_jac):
                _ = jfn(pt, py)
        jac_ns = []
        for _ in range(7):
            ts = time.perf_counter_ns()
            for _ in range(iters_jac):
                _ = jfn(pt, py)
            jac_ns.append((time.perf_counter_ns() - ts) / float(iters_jac))
        return {
            "case_id": prob.case_id,
            "n": int(prob.n),
            "iters_rhs": iters_rhs,
            "rhs_ns_median": _stats.median(rhs_ns),
            "rhs_ns_min": min(rhs_ns),
            "jac_kind": jkind,
            "iters_jac": iters_jac,
            "jac_ns_median": _stats.median(jac_ns),
            "jac_ns_min": min(jac_ns),
        }

    rows = []
    if case_id and case_id.lower() != "all":
        rows.append(measure_one(resolve_case(case_id, fixtures, mol_dir)))
    else:
        for cid, c in fixtures.items():
            if c.get("kind") == "mol_v2_r2_factorial":
                continue
            rows.append(measure_one(c))
    return {"language": "python", "mode": "model_cost", "cases": rows}


def run_single_job(
    *,
    fixtures: dict[str, dict[str, Any]],
    mode: str,
    case_id: str | None,
    arm: str | None,
    rtol: float,
    repeats: int,
    warmups: int,
    wall_cap: float | None,
    mol_dir: Path | None,
    proc_start_ns: int,
) -> dict[str, Any]:
    if mode == "model_cost":
        return run_model_cost_mode(fixtures=fixtures, case_id=case_id, mol_dir=mol_dir)
    if mode == "parity":
        return run_parity_mode(fixtures=fixtures, case_id=case_id, mol_dir=mol_dir, check_jax=False)

    if not case_id:
        raise ValueError("--case is required for solve/reuse/cold/alloc modes")
    if not arm:
        raise ValueError("--arm is required for solve/reuse/cold/alloc modes")
    if arm not in ALL_ARMS:
        raise ValueError(f"Unknown arm '{arm}'. Supported arms: {ALL_ARMS}")
    if not math.isfinite(rtol) or rtol <= 0.0:
        raise ValueError(f"Invalid rtol: {rtol}")

    case = resolve_case(case_id, fixtures, mol_dir)
    cap = float(wall_cap) if (wall_cap is not None and wall_cap > 0.0) else float(case.get("wall_cap_s", 30.0))

    if arm in SCIPY_ARMS:
        from solvers_scipy import run_scipy_job

        return run_scipy_job(
            case=case,
            arm=arm,
            mode=mode,
            rtol=rtol,
            repeats=repeats,
            warmups=warmups,
            wall_cap=cap,
            proc_start_ns=proc_start_ns,
        )
    if arm in DIFFRAX_ARMS:
        from solvers_diffrax import run_diffrax_job

        return run_diffrax_job(
            case=case,
            arm=arm,
            mode=mode,
            rtol=rtol,
            repeats=repeats,
            warmups=warmups,
            wall_cap=cap,
            proc_start_ns=proc_start_ns,
        )
    raise ValueError(f"Unsupported arm '{arm}'")


def _run_cold_subprocess(
    *,
    fixtures_path: Path,
    case_id: str,
    arm: str,
    rtol: float,
    wall_cap: float | None,
    mol_dir: Path | None,
    out_path: Path | None,
) -> dict[str, Any]:
    """Spawn a fresh Python subprocess so batch cold jobs measure true process+import+JIT startup."""
    import tempfile

    use_tmp = out_path is None
    if use_tmp:
        fd, tmp_name = tempfile.mkstemp(prefix="py_cold_", suffix=".json")
        os.close(fd)
        target_out = Path(tmp_name)
    else:
        target_out = out_path

    cmd = [
        sys.executable,
        str(Path(__file__).resolve()),
        "--fixtures",
        str(fixtures_path),
        "--mode",
        "cold",
        "--case",
        case_id,
        "--arm",
        arm,
        "--rtol",
        repr(float(rtol)),
        "--repeats",
        "1",
        "--warmups",
        "0",
        "--out",
        str(target_out),
    ]
    if wall_cap is not None and wall_cap > 0.0:
        cmd.extend(["--wall-cap", repr(float(wall_cap))])
    if mol_dir is not None:
        cmd.extend(["--mol-dir", str(mol_dir)])

    hard_timeout = max(float(wall_cap or 30.0) + 60.0, 90.0)
    t0_ns = mono_ns()
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=hard_timeout)
        subproc_s = elapsed_s(t0_ns)
        if target_out.exists() and target_out.stat().st_size > 0:
            rec = json.loads(target_out.read_text(encoding="utf-8"))
            rec["cold_process_seconds"] = subproc_s
            rec.setdefault("diagnostics", {})["cold_in_process_seconds"] = rec.get("diagnostics", {}).get(
                "cold_jit_plus_solve_seconds"
            ) or rec.get("diagnostics", {}).get("cold_solve_only_seconds")
            rec["diagnostics"]["cold_subprocess_returncode"] = int(proc.returncode)
            if out_path is not None:
                _write_json_atomic(out_path, rec)
            return rec
        raise RuntimeError(f"Cold subprocess exited rc={proc.returncode}, stderr={proc.stderr[-400:]}")
    finally:
        if use_tmp:
            target_out.unlink(missing_ok=True)


def run_batch(
    *,
    batch_path: Path,
    default_fixtures_path: Path,
    default_mode: str,
    default_rtol: float,
    default_repeats: int,
    default_warmups: int,
    default_wall_cap: float | None,
    default_mol_dir: Path | None,
    top_out: Path | None,
) -> int:
    raw = json.loads(batch_path.read_text(encoding="utf-8"))
    if isinstance(raw, list):
        defaults: dict[str, Any] = {}
        jobs = raw
    elif isinstance(raw, dict) and "jobs" in raw:
        defaults = {k: v for k, v in raw.items() if k != "jobs"}
        jobs = raw["jobs"]
    else:
        raise ValueError("Batch JSON must be a list of job dicts or {'jobs': [...]}")

    fix_cache: dict[str, dict[str, dict[str, Any]]] = {}

    def get_fixtures(p: Path) -> dict[str, dict[str, Any]]:
        key = str(p.resolve())
        if key not in fix_cache:
            fix_cache[key] = load_fixtures(p)
        return fix_cache[key]

    results: list[dict[str, Any]] = []
    for job in jobs:
        j_fix = Path(job.get("fixtures") or defaults.get("fixtures") or default_fixtures_path)
        j_mode = str(job.get("mode") or defaults.get("mode") or default_mode)
        j_case = job.get("case") or job.get("case_id") or defaults.get("case")
        j_arm = job.get("arm") or defaults.get("arm")
        j_rtol = float(job.get("rtol", defaults.get("rtol", default_rtol)))
        j_repeats = int(job.get("repeats", defaults.get("repeats", default_repeats)))
        j_warmups = int(job.get("warmups", defaults.get("warmups", default_warmups)))
        j_cap_raw = job.get("wall_cap", job.get("wall_cap_s", defaults.get("wall_cap", default_wall_cap)))
        j_cap = float(j_cap_raw) if j_cap_raw is not None else None
        j_mol_raw = job.get("mol_dir", defaults.get("mol_dir", default_mol_dir))
        j_mol = Path(j_mol_raw) if j_mol_raw is not None else None
        j_out_raw = job.get("out")
        j_out = Path(j_out_raw) if j_out_raw else None

        if j_mode == "cold":
            rec = _run_cold_subprocess(
                fixtures_path=j_fix,
                case_id=str(j_case),
                arm=str(j_arm),
                rtol=j_rtol,
                wall_cap=j_cap,
                mol_dir=j_mol,
                out_path=j_out,
            )
        else:
            rec = run_single_job(
                fixtures=get_fixtures(j_fix),
                mode=j_mode,
                case_id=j_case,
                arm=j_arm,
                rtol=j_rtol,
                repeats=j_repeats,
                warmups=j_warmups,
                wall_cap=j_cap,
                mol_dir=j_mol,
                proc_start_ns=PROC_START_NS,
            )
            if j_out is not None:
                _write_json_atomic(j_out, rec)
        results.append(rec)

    if top_out is not None:
        if top_out.suffix == ".jsonl":
            _write_jsonl_atomic(top_out, results)
        else:
            _write_json_atomic(
                top_out,
                {
                    "schema": "vigilode.adversarial-bench.batch-results.v1",
                    "language": "python",
                    "job_count": len(results),
                    "results": results,
                },
            )
    else:
        print(json.dumps({"language": "python", "job_count": len(results), "results": results}, allow_nan=False))
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="VIGILODE-ADV-BENCH-20261206 Python (SciPy + JAX/Diffrax) Runner")
    ap.add_argument("--fixtures", type=Path, default=DEFAULT_FIXTURES, help="Path to spec_fixtures.json")
    ap.add_argument(
        "--mode",
        choices=["parity", "model_cost", "solve", "reuse", "cold", "alloc"],
        default="solve",
        help="Execution mode",
    )
    ap.add_argument("--case", type=str, default=None, help="Case ID (or 'all' in parity mode)")
    ap.add_argument("--arm", type=str, default=None, help=f"Solver arm ({', '.join(ALL_ARMS)})")
    ap.add_argument("--rtol", type=float, default=1.0e-6, help="Relative tolerance")
    ap.add_argument("--repeats", type=int, default=7, help="Number of retained timed repeats after warmups")
    ap.add_argument("--warmups", type=int, default=2, help="Number of warmup solves before timed repeats")
    ap.add_argument("--wall-cap", type=float, default=None, help="Per-solve wall-clock cap in seconds")
    ap.add_argument("--mol-dir", type=Path, default=None, help="Directory of exported Suite D MOL operators")
    ap.add_argument("--out", type=Path, default=None, help="Output JSON (or .jsonl in batch mode) path")
    ap.add_argument("--batch", type=Path, default=None, help="Batch jobs JSON file for amortized warm execution")
    ap.add_argument("--worker", action="store_true", help="Persistent stdin/stdout JSON-lines worker mode")
    ap.add_argument("--list-arms", action="store_true", help="Print supported arms and exit")
    args = ap.parse_args()

    if args.list_arms:
        print(json.dumps({"scipy_arms": sorted(SCIPY_ARMS), "diffrax_arms": sorted(DIFFRAX_ARMS)}, indent=2))
        return 0

    if args.worker:
        fixtures_cache: dict[str, dict[str, Any]] = {}
        def get_fix(p: Path) -> dict[str, Any]:
            k = str(p)
            if k not in fixtures_cache:
                fixtures_cache[k] = load_fixtures(p)
            return fixtures_cache[k]
        for raw_line in sys.stdin:
            line = raw_line.strip()
            if not line:
                continue
            req = json.loads(line)
            if req.get("cmd") == "quit":
                break
            fix_p = Path(req.get("fixtures") or args.fixtures)
            mol_p = Path(req["mol_dir"]) if req.get("mol_dir") else args.mol_dir
            rec = run_single_job(
                fixtures=get_fix(fix_p),
                mode=str(req.get("mode", "solve")),
                case_id=str(req["case_id"]),
                arm=str(req["arm"]),
                rtol=float(req.get("rtol", 1.0e-6)),
                repeats=int(req.get("repeats", 1)),
                warmups=int(req.get("warmups", 0)),
                wall_cap=float(req["wall_cap"]) if req.get("wall_cap") is not None else None,
                mol_dir=mol_p,
                proc_start_ns=PROC_START_NS,
            )
            diag = rec.setdefault("diagnostics", {})
            diag["isa_target"] = "native_x86_64_xla_or_openblas"
            diag["worker_mode"] = True
            sys.stdout.write(json.dumps(rec, separators=(",", ":"), allow_nan=False) + "\n")
            sys.stdout.flush()
        return 0

    if args.batch is not None:
        return run_batch(
            batch_path=args.batch,
            default_fixtures_path=args.fixtures,
            default_mode=args.mode,
            default_rtol=args.rtol,
            default_repeats=args.repeats,
            default_warmups=args.warmups,
            default_wall_cap=args.wall_cap,
            default_mol_dir=args.mol_dir,
            top_out=args.out,
        )

    fixtures = load_fixtures(args.fixtures)
    result = run_single_job(
        fixtures=fixtures,
        mode=args.mode,
        case_id=args.case,
        arm=args.arm,
        rtol=args.rtol,
        repeats=args.repeats,
        warmups=args.warmups,
        wall_cap=args.wall_cap,
        mol_dir=args.mol_dir,
        proc_start_ns=PROC_START_NS,
    )

    if args.out is not None and str(args.out) != "-":
        _write_json_atomic(args.out, result)
    else:
        print(json.dumps(result, indent=2, allow_nan=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
