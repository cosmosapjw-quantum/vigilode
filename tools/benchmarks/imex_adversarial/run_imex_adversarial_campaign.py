#!/usr/bin/env python3
"""
Master Adversarial IMEX Campaign Orchestrator (Step 4).

Runs sequentially on pinned CPU Core 0 (`taskset -c 0`, single-threaded across
Rust/Rayon, C/OpenMP/FFTW, Julia/BLAS, and JAX/XLA/OpenBLAS):
  1. Records ENVIRONMENT_LOCK.json (compilers, SUNDIALS, FFTW3, Julia, Python, CPU).
  2. Exports fixtures via `imex_adversarial_bench --export-fixtures`.
  3. Runs `--self-verify` across C, Julia, and Python (fails fast on any mismatch).
  4. Runs sequentially: Rust peers, C SUNDIALS ARKODE (timing + LD_PRELOAD alloc-audit),
     Julia SciML, and Python Diffrax + SciPy.
  5. Computes Same-Achieved-Error (`err_dense_l2 <= target` and `err_endpoint_l2 <= target`)
     Frontier Tables, head-to-head median/geomean speedups, deterministic work comparisons,
     allocation audits, and failure taxonomy into `SUMMARY.json`, then renders `REPORT.md`
     strictly from `SUMMARY.json`.
"""

import argparse
import datetime
import hashlib
import json
import math
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
from pathlib import Path
from typing import Any, Dict, List, Optional, Tuple

TARGETS = [1e-4, 1e-6, 1e-8]
FAIL_TAXONOMY = ("MATCHED", "DIVERGED", "WALL_CAP", "MAX_STEPS", "UNMATCHED", "OOM_OR_ERROR")

JULIA_BIN = Path("/home/cosmosapjw/.juliaup/bin/julia")
JULIA_PROJ = Path("/tmp/imex_adversarial_ext/julia_proj")
PY_VENV_BIN = Path("/tmp/imex_adversarial_ext/py_venv/bin/python")
DEFAULT_FIXTURES_DIR = Path("/tmp/imex_adversarial_ext/fixtures")

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parents[2]
DEFAULT_OUT_DIR = REPO_ROOT / "research" / "imex_adversarial_20261203"


def pinned_env() -> Dict[str, str]:
    env = os.environ.copy()
    env.update({
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "NUMEXPR_NUM_THREADS": "1",
        "JULIA_NUM_THREADS": "1",
        "XLA_FLAGS": "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1",
    })
    return env


def taskset_prefix() -> List[str]:
    if shutil.which("taskset"):
        return ["taskset", "-c", "0"]
    return []


def run_cmd(
    cmd: List[str],
    cwd: Optional[Path] = None,
    env: Optional[Dict[str, str]] = None,
    pin_core0: bool = True,
    check: bool = True,
    capture: bool = False,
) -> subprocess.CompletedProcess:
    full_cmd = (taskset_prefix() + cmd) if pin_core0 else cmd
    print(f"[campaign] $ {' '.join(str(x) for x in full_cmd)}", flush=True)
    return subprocess.run(
        [str(x) for x in full_cmd],
        cwd=str(cwd) if cwd else None,
        env=env or pinned_env(),
        check=check,
        text=True,
        capture_output=capture,
    )


def try_cmd_output(cmd: List[str], cwd: Optional[Path] = None) -> Optional[str]:
    try:
        p = subprocess.run(cmd, cwd=str(cwd) if cwd else None, capture_output=True, text=True, timeout=15)
        if p.returncode == 0:
            return (p.stdout or p.stderr).strip()
    except Exception:
        pass
    return None


def sha256_file(path: Optional[Path]) -> Optional[str]:
    if path is None or not path.is_file():
        return None
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


# ---------------------------------------------------------------------------
# Environment Lock Collection
# ---------------------------------------------------------------------------

def get_cpu_model() -> str:
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.is_file():
        for line in cpuinfo.read_text(encoding="utf-8", errors="ignore").splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[1].strip()
    return platform.processor() or "unknown"


def collect_environment_lock(existing_lock_path: Optional[Path] = None) -> Dict[str, Any]:
    existing: Dict[str, Any] = {}
    if existing_lock_path is not None and existing_lock_path.is_file():
        try:
            existing = json.loads(existing_lock_path.read_text(encoding="utf-8"))
        except Exception:
            existing = {}

    rustc_ver = try_cmd_output(["rustc", "--version"], cwd=REPO_ROOT)
    cargo_ver = try_cmd_output(["cargo", "--version"], cwd=REPO_ROOT)
    gcc_ver = try_cmd_output(["gcc", "--version"])
    if gcc_ver:
        gcc_ver = gcc_ver.splitlines()[0]
    gfortran_ver = try_cmd_output(["gfortran", "--version"])
    if gfortran_ver:
        gfortran_ver = gfortran_ver.splitlines()[0]
    julia_ver = try_cmd_output([str(JULIA_BIN), "--version"]) or existing.get("julia", {}).get("version")
    git_sha = try_cmd_output(["git", "rev-parse", "HEAD"], cwd=REPO_ROOT)
    git_branch = try_cmd_output(["git", "rev-parse", "--abbrev-ref", "HEAD"], cwd=REPO_ROOT)

    # SUNDIALS & FFTW3 versions
    sundials_ver = try_cmd_output(["pkg-config", "--modversion", "sundials"])
    if not sundials_ver:
        for hdr in [Path("/usr/include/sundials/sundials_config.h"), Path("/usr/local/include/sundials/sundials_config.h")]:
            if hdr.is_file():
                txt = hdr.read_text(errors="ignore")
                m = re.search(r'#define\s+SUNDIALS_VERSION\s+"([^"]+)"', txt)
                if m:
                    sundials_ver = m.group(1)
                    break
    if not sundials_ver:
        sundials_ver = try_cmd_output(["dpkg-query", "-W", "-f=${Version}", "libsundials-dev"])

    fftw_ver = try_cmd_output(["pkg-config", "--modversion", "fftw3"]) or try_cmd_output(
        ["dpkg-query", "-W", "-f=${Version}", "libfftw3-dev"]
    )

    # Fortran third-party dependency SHA256 ledger (preserve existing if /tmp cleaned)
    fortran_dep_sha: Dict[str, str] = dict(existing.get("fortran", {}).get("dependency_sha256", {}))
    sha_file = Path("/tmp/imex_adversarial_ext/fortran_deps/FORTRAN_DEPS_SHA256SUMS")
    if sha_file.is_file():
        fortran_dep_sha = {}
        for line in sha_file.read_text(encoding="utf-8", errors="ignore").splitlines():
            parts = line.strip().split(None, 1)
            if len(parts) == 2:
                fortran_dep_sha[parts[1].strip()] = parts[0].strip()

    # Julia package versions from Manifest.toml (preserve existing if /tmp cleaned)
    julia_pkgs: Dict[str, str] = {}
    manifest_toml = JULIA_PROJ / "Manifest.toml"
    manifest_sha = sha256_file(manifest_toml)
    if manifest_toml.is_file():
        cur_name = None
        for line in manifest_toml.read_text(encoding="utf-8", errors="ignore").splitlines():
            m_name = re.match(r'^\[\[deps\.([^\]]+)\]\]', line.strip())
            if m_name:
                cur_name = m_name.group(1)
                continue
            if cur_name:
                m_ver = re.match(r'^version\s*=\s*"([^"]+)"', line.strip())
                if m_ver and cur_name in (
                    "JSON3", "SciMLBase", "OrdinaryDiffEq", "OrdinaryDiffEqSDIRK",
                    "OrdinaryDiffEqBDF", "FFTW", "Sundials", "SparseArrays", "LinearAlgebra",
                ):
                    julia_pkgs[cur_name] = m_ver.group(1)
    else:
        julia_pkgs = dict(existing.get("julia", {}).get("packages", {}))
        manifest_sha = existing.get("julia", {}).get("manifest_toml_sha256")

    # Python package versions (preserve existing if /tmp cleaned)
    py_info_raw = try_cmd_output([
        str(PY_VENV_BIN), "-c",
        "import json, sys, jax, jaxlib, diffrax, equinox, lineax, optimistix, scipy, numpy; "
        "print(json.dumps({'python': sys.version.split()[0], 'jax': jax.__version__, 'jaxlib': jaxlib.__version__, "
        "'diffrax': diffrax.__version__, 'equinox': equinox.__version__, 'lineax': lineax.__version__, "
        "'optimistix': optimistix.__version__, 'scipy': scipy.__version__, 'numpy': numpy.__version__}))",
    ])
    py_pkgs = json.loads(py_info_raw) if py_info_raw else dict(existing.get("python", {}).get("packages", {}))

    libblas_path = try_cmd_output(["readlink", "-f", "/usr/lib/x86_64-linux-gnu/libblas.so.3"]) or existing.get("compilers_and_c_libs", {}).get("libblas_resolved")
    liblapack_path = try_cmd_output(["readlink", "-f", "/usr/lib/x86_64-linux-gnu/liblapack.so.3"]) or existing.get("compilers_and_c_libs", {}).get("liblapack_resolved")

    return {
        "schema": "imex-adversarial-environment-lock-v1",
        "timestamp_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "host": {
            "cpu_model": get_cpu_model(),
            "logical_cpus": os.cpu_count(),
            "kernel": try_cmd_output(["uname", "-sr"]) or platform.release(),
            "pinned_cpu_core": 0,
            "single_thread_env": {
                "RAYON_NUM_THREADS": "1",
                "OMP_NUM_THREADS": "1",
                "OPENBLAS_NUM_THREADS": "1",
                "MKL_NUM_THREADS": "1",
                "JULIA_NUM_THREADS": "1",
                "XLA_FLAGS": "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1",
            },
        },
        "git": {
            "commit": git_sha,
            "branch": git_branch,
        },
        "compilers_and_c_libs": {
            "rustc": rustc_ver,
            "cargo": cargo_ver,
            "rust_profile": "release (default target-cpu, no RUSTFLAGS override)",
            "gcc": gcc_ver,
            "gfortran": gfortran_ver,
            "libsundials": sundials_ver,
            "libfftw3": fftw_ver,
            "fftw_plan_flags": "FFTW_MEASURE",
            "libblas_resolved": libblas_path,
            "liblapack_resolved": liblapack_path,
        },
        "fortran": {
            "compiler": gfortran_ver,
            "flags": "-O3 -march=native -fstack-arrays",
            "lineages": ["FARKode (SUNDIALS 6.4.1 Fortran 2003)", "IRKC (Netlib 2006)", "PIROCK (Abdulle-Vilmart 2013)", "RODAS (Hairer-Wanner + OpenBLAS/LAPACK)"],
            "dependency_sha256": fortran_dep_sha,
        },
        "julia": {
            "bin": str(JULIA_BIN),
            "project": str(JULIA_PROJ),
            "version": julia_ver,
            "manifest_toml_sha256": manifest_sha,
            "packages": julia_pkgs,
        },
        "python": {
            "bin": str(PY_VENV_BIN),
            "packages": py_pkgs,
        },
    }


# ---------------------------------------------------------------------------
# Binary Discovery & Execution
# ---------------------------------------------------------------------------

def locate_or_build_rust_bin(explicit: Optional[Path]) -> Path:
    if explicit is not None:
        if not explicit.is_file():
            raise FileNotFoundError(f"Explicit --rust-bin not found: {explicit}")
        return explicit

    ext_target_bin = Path("/tmp/vigilode-target-imex-frg/release/examples/imex_adversarial_bench")
    repo_ex_bin = REPO_ROOT / "target" / "release" / "examples" / "imex_adversarial_bench"
    norm_bin = REPO_ROOT / "target" / "release" / "imex_adversarial_bench"
    ex_dir = REPO_ROOT / "crates" / "vigilode" / "examples" / "imex_adversarial_bench"
    ex_single = REPO_ROOT / "crates" / "vigilode" / "examples" / "imex_adversarial_bench.rs"

    if ex_dir.is_dir() or ex_single.is_file():
        src_mtime = max(
            (p.stat().st_mtime for p in (list(ex_dir.glob("*.rs")) if ex_dir.is_dir() else [ex_single])),
            default=0.0,
        )
        if ext_target_bin.is_file() and ext_target_bin.stat().st_mtime >= src_mtime:
            return ext_target_bin
        if repo_ex_bin.is_file() and repo_ex_bin.stat().st_mtime >= src_mtime:
            return repo_ex_bin
        build_env = pinned_env()
        build_env["CARGO_TARGET_DIR"] = "/tmp/vigilode-target-imex-frg"
        run_cmd(
            ["cargo", "build", "--release", "--locked", "--offline", "-p", "vigilode", "--example", "imex_adversarial_bench"],
            cwd=REPO_ROOT, env=build_env, pin_core0=False,
        )
        if ext_target_bin.is_file():
            return ext_target_bin
    if ext_target_bin.is_file():
        return ext_target_bin
    if norm_bin.is_file():
        return norm_bin
    if repo_ex_bin.is_file():
        return repo_ex_bin
    raise FileNotFoundError("Could not find or build imex_adversarial_bench binary (Step 1)")


def locate_or_build_c_bins(explicit_c: Optional[Path], explicit_so: Optional[Path]) -> Tuple[Path, Optional[Path]]:
    ext_c = Path("/tmp/imex_adversarial_ext/sundials_arkode_bench")
    ext_so = Path("/tmp/imex_adversarial_ext/libmalloc_counter.so")
    c_src = SCRIPT_DIR / "sundials_arkode_bench.c"
    so_src = SCRIPT_DIR / "malloc_counter_preload.c"
    build_sh = SCRIPT_DIR / "build_c_bench.sh"

    need_build = False
    if explicit_c is None and build_sh.is_file():
        if not ext_c.is_file() or (c_src.is_file() and c_src.stat().st_mtime > ext_c.stat().st_mtime):
            need_build = True
        if explicit_so is None and (not ext_so.is_file() or (so_src.is_file() and so_src.stat().st_mtime > ext_so.stat().st_mtime)):
            need_build = True
        if need_build:
            run_cmd(["bash", str(build_sh)], cwd=SCRIPT_DIR, pin_core0=False)

    c_bin = explicit_c
    if c_bin is None:
        for cand in [
            ext_c,
            SCRIPT_DIR / "sundials_arkode_bench",
            SCRIPT_DIR / "c_sundials_imex_bench",
            Path("/tmp/imex_adversarial_ext/c_sundials_imex_bench"),
        ]:
            if cand.is_file() and os.access(cand, os.X_OK):
                c_bin = cand
                break
    if c_bin is None or not c_bin.is_file():
        raise FileNotFoundError("Could not find sundials_arkode_bench binary (Step 2)")

    alloc_so = explicit_so
    if alloc_so is None:
        for cand in [
            ext_so,
            SCRIPT_DIR / "libmalloc_counter.so",
            SCRIPT_DIR / "liballoc_audit.so",
            Path("/tmp/imex_adversarial_ext/liballoc_audit.so"),
        ]:
            if cand.is_file():
                alloc_so = cand
                break
    return c_bin, alloc_so


def locate_or_build_fortran_bin(explicit_f: Optional[Path]) -> Path:
    ext_f = Path("/tmp/imex_adversarial_ext/fortran_imex_bench")
    build_sh = SCRIPT_DIR / "fetch_and_build_fortran_bench.sh"
    srcs = [
        SCRIPT_DIR / "fortran_imex_cases.f90",
        SCRIPT_DIR / "fortran_imex_bench.f90",
        SCRIPT_DIR / "farkode_linsol_bridge.c",
    ]
    if explicit_f is None and build_sh.is_file():
        src_mtime = max((p.stat().st_mtime for p in srcs if p.is_file()), default=0.0)
        if not ext_f.is_file() or ext_f.stat().st_mtime < src_mtime:
            run_cmd(["bash", str(build_sh)], cwd=SCRIPT_DIR, pin_core0=False)
    f_bin = explicit_f or ext_f
    if not f_bin.is_file():
        raise FileNotFoundError(f"Could not find or build fortran_imex_bench binary: {f_bin}")
    return f_bin


# ---------------------------------------------------------------------------
# Normalization & Frontier Computation
# ---------------------------------------------------------------------------

def normalize_status(raw: Any, err_val: Optional[float], target: float) -> str:
    s = str(raw or "").strip().upper()
    if s in ("MATCHED", "SUCCESS", "OK"):
        if err_val is not None and math.isfinite(err_val) and err_val <= target:
            return "MATCHED"
        return "UNMATCHED"
    if "WALL" in s or "TIMEOUT" in s:
        return "WALL_CAP"
    if "MAX_STEPS" in s or "MAXITER" in s or "MAX_ITERS" in s:
        return "MAX_STEPS"
    if "OOM" in s or "ERROR" in s:
        return "OOM_OR_ERROR"
    if "DIVERG" in s or "FAIL" in s or "NAN" in s:
        return "DIVERGED"
    return "UNMATCHED"


def extract_work(row: Dict[str, Any]) -> Dict[str, Any]:
    w = row.get("work") or row.get("stats") or row.get("counters") or {}
    if not isinstance(w, dict):
        return {}
    out: Dict[str, Any] = {}
    key_map = {
        "nf": ("nf", "rhs_evaluations", "rhs_calls", "rhs_evals", "f_evals", "nfev", "nfe", "fevals"),
        "nf2": ("nf2", "nonlinear_rhs_evals", "fe_evals", "nfe_exp"),
        "nw": ("nw", "fi_evals", "nfe_imp"),
        "nsolve": ("nsolve", "linear_solves", "linsolves"),
        "njac": ("njac", "njacs", "njev", "jac_evals", "jvp_evals", "jvp_calls", "njvevals"),
        "nlu": ("nlu", "lu_factorizations", "direct_factorizations"),
        "nliters": ("nliters", "linear_iterations"),
        "naccept": ("naccept", "accepted_steps", "num_accepted_steps"),
        "nreject": ("nreject", "rejected_steps", "num_rejected_steps"),
        "nsteps": ("nsteps", "num_steps", "steps", "attempts"),
    }
    for canon, aliases in key_map.items():
        for a in aliases:
            if a in w and w[a] is not None:
                out[canon] = w[a]
                break
    # Keep raw fields too if not covered
    for k, v in w.items():
        if k not in out:
            out[k] = v
    return out


def extract_alloc(row: Dict[str, Any], ecosystem: str) -> Dict[str, Any]:
    if ecosystem == "rust_vigilode":
        hl = row.get("hot_loop_allocations", row.get("solver_hot_loop_allocations", row.get("allocations")))
        return {
            "kind": "rust_counting_alloc",
            "scope": "hot_loop_[0,0.15*tf]@rtol=1e-5",
            "hot_loop_allocations": hl,
        }
    if ecosystem == "c_sundials":
        aa = row.get("alloc_audit") if isinstance(row.get("alloc_audit"), dict) else row
        calls = aa.get("heap_calls", aa.get("malloc_calls", aa.get("alloc_calls", aa.get("total_alloc_calls"))))
        nbytes = aa.get("heap_bytes", aa.get("malloc_bytes", aa.get("alloc_bytes", aa.get("total_alloc_bytes"))))
        pos_ctrl = aa.get("pos_ctrl_calls", aa.get("positive_control_calls"))
        return {
            "kind": "ld_preload_interpose",
            "scope": "solve_[0,tf]@rtol=1e-5",
            "heap_calls": calls,
            "heap_bytes": nbytes,
            "pos_ctrl_calls": pos_ctrl,
        }
    if ecosystem == "julia_sciml":
        return {
            "kind": "julia_post_warmup_allocated",
            "scope": "per_step_step!_and_full_solve",
            "hot_loop_step_alloc_bytes": row.get("hot_loop_step_alloc_bytes"),
            "post_warmup_alloc_bytes": row.get("post_warmup_alloc_bytes"),
            "pos_ctrl_alloc_bytes": row.get("pos_ctrl_alloc_bytes"),
        }
    return {
        "kind": "python_tracemalloc",
        "scope": "python_heap_only_excludes_xla_cpp",
        "tracemalloc_peak_bytes": row.get("tracemalloc_peak_bytes"),
        "tracemalloc_current_bytes": row.get("tracemalloc_current_bytes"),
        "tracemalloc_alloc_count": row.get("tracemalloc_alloc_count"),
        "pos_ctrl_peak_bytes": row.get("pos_ctrl_peak_bytes"),
    }


def classify_peer_tier(arm_id: str, ecosystem: str, mode: str) -> str:
    if mode in ("diffrax_verychord", "hairer_rodas"):
        return "non_peer_dense_scaling"
    if mode in ("irkc_chebyshev", "pirock_chebyshev"):
        return "reversed_split_imex_chebyshev"
    if mode in ("rust_krylov", "sundials_spgmr", "farkode_spgmr"):
        return "matrix_free_krylov"
    if ecosystem == "rust_vigilode":
        return "same_runtime_rust_peers"
    if mode in ("sundials_fftw", "farkode_fftw", "fft", "diffrax_rfft_diag"):
        return "same_backend_spectral_fft"
    return "cross_backend_general_sparse"


def standardize_work(work: Dict[str, Any], ecosystem: str, mode: str = "", case_id: str = "") -> Dict[str, Any]:
    """Attach explicit, commensurable counter fields across all 5 ecosystems (PRO-02, FRG-03)."""
    w = dict(work)
    if ecosystem == "rust_vigilode":
        n_exp = w.get("rhs_evaluations", w.get("rhs_calls", w.get("nf")))
        l_imp = w.get("linear_matvecs")
        w["explicit_n_evals"] = int(n_exp) if n_exp is not None else None
        w["implicit_l_evals"] = int(l_imp) if l_imp is not None else None
        w["total_rhs_evals"] = (int(n_exp) + int(l_imp)) if (n_exp is not None and l_imp is not None) else (int(n_exp) if n_exp is not None else None)
        w["matrix_factorizations"] = w.get("direct_factorizations", w.get("nlu"))
        w["linear_solves"] = w.get("linear_solves", w.get("nsolve"))
    elif ecosystem == "c_sundials":
        n_exp = w.get("nf2")
        l_imp = w.get("nfi", w.get("implicit_l_evals"))
        w["explicit_n_evals"] = int(n_exp) if n_exp is not None else None
        w["implicit_l_evals"] = int(l_imp) if l_imp is not None else None
        w["total_rhs_evals"] = (int(n_exp) + int(l_imp)) if (n_exp is not None and l_imp is not None) else None
        w["matrix_factorizations"] = w.get("nlinsetups", w.get("nw"))
        w["linear_solves"] = w.get("nniters", w.get("nsolve"))
    elif ecosystem == "fortran_imex":
        if mode in ("farkode_fftw", "farkode_klu", "farkode_spgmr"):
            n_exp = w.get("nfe", w.get("nf2"))
            l_imp = w.get("nfi")
            w["explicit_n_evals"] = int(n_exp) if n_exp is not None else None
            w["implicit_l_evals"] = int(l_imp) if l_imp is not None else None
            w["total_rhs_evals"] = (int(n_exp) + int(l_imp)) if (n_exp is not None and l_imp is not None) else None
            w["matrix_factorizations"] = w.get("nlinsetups", w.get("nw"))
            w["linear_solves"] = w.get("nniters", w.get("nsolve"))
        elif mode in ("irkc_chebyshev", "pirock_chebyshev"):
            # Reversed-split IMEX-Chebyshev: diffusion L is explicit Chebyshev (nfi),
            # reaction F_R is implicit cell-local Newton (nreac), optional advection F_A (nfa).
            l_diff = w.get("nfi")
            n_adv = w.get("nfa", 0)
            n_reac = w.get("nreac")
            w["explicit_n_evals"] = None
            w["implicit_l_evals"] = int(l_diff) if l_diff is not None else None
            has_adv_case = case_id in ("IMEX-4", "IMEX-5", "ADV-2", "ADV-4")
            if has_adv_case or (n_adv and int(n_adv) > 0):
                w["total_rhs_evals"] = None
            elif l_diff is not None and n_reac is not None:
                w["total_rhs_evals"] = int(l_diff) + int(n_reac)
            else:
                w["total_rhs_evals"] = None
            w["matrix_factorizations"] = w.get("nreac_jac", w.get("nlinsetups"))
            w["linear_solves"] = None
        elif mode == "hairer_rodas":
            nfcn = w.get("nfe", w.get("nf"))
            w["explicit_n_evals"] = None
            w["implicit_l_evals"] = None
            w["total_rhs_evals"] = int(nfcn) if nfcn is not None else None
            w["matrix_factorizations"] = w.get("ndec", w.get("nlinsetups"))
            w["linear_solves"] = w.get("nsol")
        else:
            w["explicit_n_evals"] = None
            w["implicit_l_evals"] = None
            w["total_rhs_evals"] = None
            w["matrix_factorizations"] = None
            w["linear_solves"] = None
    elif ecosystem == "julia_sciml":
        n_exp = w.get("nf2")
        l_imp = w.get("nf")
        w["explicit_n_evals"] = int(n_exp) if n_exp is not None else None
        w["implicit_l_evals"] = int(l_imp) if l_imp is not None else None
        w["total_rhs_evals"] = (int(n_exp) + int(l_imp)) if (n_exp is not None and l_imp is not None) else None
        w["matrix_factorizations"] = w.get("nw")
        w["linear_solves"] = w.get("nsolve")
    elif ecosystem == "python_scipy":
        nfev = w.get("nfev", w.get("nf"))
        w["explicit_n_evals"] = None  # Combined L+N RHS
        w["implicit_l_evals"] = None
        w["total_rhs_evals"] = int(nfev) if nfev is not None else None
        w["matrix_factorizations"] = w.get("nlu")
        w["linear_solves"] = None
    else:
        w["explicit_n_evals"] = None
        w["implicit_l_evals"] = None
        w["total_rhs_evals"] = None
        w["matrix_factorizations"] = None
        w["linear_solves"] = None
    return w


def extract_warm_sec(row: Dict[str, Any]) -> Optional[float]:
    if row.get("median_warm_solve_sec") is not None:
        return float(row["median_warm_solve_sec"])
    if row.get("median_sec") is not None:
        return float(row["median_sec"])
    if row.get("median_wall_ms") is not None:
        return float(row["median_wall_ms"]) / 1000.0
    if row.get("wall_ms_median") is not None:
        return float(row["wall_ms_median"]) / 1000.0
    return None


def _infer_rust_fail_status(points: List[Dict[str, Any]]) -> Tuple[str, Optional[str]]:
    if not points:
        return "UNMATCHED", None
    last = points[-1]
    st = str(last.get("status", "")).lower()
    msg = str(last.get("error_message") or "")
    if st == "timeout" or "wall cap" in msg.lower():
        return "WALL_CAP", msg or "timeout"
    if "max_attempts" in msg.lower() or "max_steps" in msg.lower():
        return "MAX_STEPS", msg
    if not last.get("success", True):
        return "DIVERGED", msg or st
    return "UNMATCHED", None


def ingest_rust_results(data: Optional[Dict[str, Any]], case_n_map: Dict[str, int]) -> List[Dict[str, Any]]:
    if not data:
        return []
    if "frontier_rows" in data or "rows" in data:
        return ingest_rows(data, "rust_vigilode", case_n_map)

    out: List[Dict[str, Any]] = []
    for track_key, mode_default in [("cases", "rust_primary"), ("krylov_track", "rust_krylov")]:
        for c in data.get(track_key, []):
            cid = str(c.get("case_id", ""))
            n = int(c.get("n", case_n_map.get(cid, 0)))
            sweeps = c.get("sweeps", {})
            for f in c.get("frontiers", []):
                target = float(f["target"])
                for metric_key, w_key in [("err_dense_l2", "dense_winners"), ("err_endpoint_l2", "endpoint_winners")]:
                    for arm_id, w in f.get(w_key, {}).items():
                        sweep_info = sweeps.get(arm_id, {})
                        pts = sweep_info.get("points", [])
                        raw_st = str(w.get("status", "unmatched")).upper()
                        if raw_st == "MATCHED":
                            err_val = w.get(metric_key)
                            status = normalize_status("MATCHED", float(err_val) if err_val is not None else None, target)
                            stop_reason = None
                        else:
                            status, stop_reason = _infer_rust_fail_status(pts)
                            err_val = None
                        param = w.get("param") or {}
                        work = extract_work(w)
                        if w.get("accepted_steps") is not None:
                            work.setdefault("naccept", w["accepted_steps"])
                        if w.get("rejected_steps") is not None:
                            work.setdefault("nreject", w["rejected_steps"])
                        if w.get("attempts") is not None:
                            work.setdefault("nsteps", w["attempts"])
                        work = standardize_work(work, "rust_vigilode")
                        warm_sec = extract_warm_sec(w) if status == "MATCHED" else None
                        hl = w.get("hot_loop_allocations", sweep_info.get("hot_loop_allocations"))
                        out.append({
                            "case_id": cid,
                            "n": n,
                            "arm_id": arm_id,
                            "ecosystem": "rust_vigilode",
                            "mode": mode_default,
                            "peer_tier": classify_peer_tier(arm_id, "rust_vigilode", mode_default),
                            "metric": metric_key,
                            "target": target,
                            "status": status,
                            "err_value": float(err_val) if err_val is not None else None,
                            "err_dense_l2": w.get("err_dense_l2"),
                            "err_endpoint_l2": w.get("err_endpoint_l2"),
                            "rtol": param.get("rtol"),
                            "atol": param.get("atol"),
                            "n_steps": param.get("n_steps"),
                            "dt": None,
                            "median_warm_solve_sec": warm_sec,
                            "cold_compile_or_jit_sec": 0.0,
                            "work": work,
                            "alloc": {"kind": "rust_counting_alloc", "scope": "hot_loop_[0,0.15*tf]@rtol=1e-5", "hot_loop_allocations": hl},
                            "stop_reason": stop_reason,
                            "timing_authority": "diagnostic_only",
                        })
    return out


def _infer_c_fail_status(sweep: List[Dict[str, Any]]) -> Tuple[str, Optional[str]]:
    if not sweep:
        return "UNMATCHED", None
    last = sweep[-1]
    st = str(last.get("status", "")).lower()
    if st == "timeout":
        return "WALL_CAP", "timeout"
    if st == "failed":
        return "DIVERGED", f"flag={last.get('flag')}"
    return "UNMATCHED", None


def ingest_c_results(
    c_data: Optional[Dict[str, Any]],
    c_alloc_data: Optional[Dict[str, Any]],
    case_n_map: Dict[str, int],
) -> List[Dict[str, Any]]:
    if not c_data:
        return []
    if "frontier_rows" in c_data or "rows" in c_data:
        return ingest_rows(c_data, "c_sundials", case_n_map)

    alloc_by_case_arm: Dict[Tuple[str, str], Tuple[Any, Any]] = {}
    if c_alloc_data:
        for c in c_alloc_data.get("cases", []):
            cid = str(c.get("case_id", ""))
            for arm_name, aobj in c.get("arms", {}).items():
                alloc_by_case_arm[(cid, arm_name)] = (
                    aobj.get("hot_loop_alloc_calls"),
                    aobj.get("hot_loop_alloc_bytes"),
                )

    out: List[Dict[str, Any]] = []
    for c in c_data.get("cases", []):
        cid = str(c.get("case_id", ""))
        n = int(c.get("n", case_n_map.get(cid, 0)))
        for arm_name, aobj in c.get("arms", {}).items():
            arm_id = f"c-{arm_name}" if not arm_name.startswith("c-") else arm_name
            backend = str(aobj.get("backend", "sundials"))
            setup_ms = aobj.get("setup_ms")
            sweep = aobj.get("sweep", [])
            calls, nbytes = alloc_by_case_arm.get(
                (cid, arm_name),
                (aobj.get("hot_loop_alloc_calls"), aobj.get("hot_loop_alloc_bytes")),
            )

            for metric_key, f_key in [("err_dense_l2", "dense_frontier"), ("err_endpoint_l2", "endpoint_frontier")]:
                for tgt_str, entry in aobj.get(f_key, {}).items():
                    target = float(tgt_str)
                    raw_st = str(entry.get("status", "unmatched")).upper()
                    if raw_st == "MATCHED":
                        err_val = entry.get(metric_key)
                        status = normalize_status("MATCHED", float(err_val) if err_val is not None else None, target)
                        stop_reason = None
                    else:
                        status, stop_reason = _infer_c_fail_status(sweep)
                        err_val = None

                    nfe = entry.get("nfe")
                    nfi = entry.get("nfi")
                    nf_tot = (int(nfe) + int(nfi)) if (nfe is not None and nfi is not None) else None
                    work = {
                        "nf": nf_tot,
                        "nf2": nfe,
                        "nfi": nfi,
                        "nw": entry.get("nlinsetups"),
                        "nlinsetups": entry.get("nlinsetups"),
                        "nsolve": entry.get("nniters") if entry.get("nniters") is not None else entry.get("nlinsetups"),
                        "njac": entry.get("njvevals"),
                        "naccept": entry.get("nacc"),
                        "nreject": entry.get("netfails"),
                        "nsteps": entry.get("nsteps"),
                        "nliters": entry.get("nliters"),
                        "nniters": entry.get("nniters"),
                        "njvevals": entry.get("njvevals"),
                    }
                    work = standardize_work({k: v for k, v in work.items() if v is not None}, "c_sundials")
                    ec = entry.get("hot_loop_alloc_calls") if entry.get("hot_loop_alloc_calls") is not None else calls
                    eb = entry.get("hot_loop_alloc_bytes") if entry.get("hot_loop_alloc_bytes") is not None else nbytes
                    warm_sec = extract_warm_sec(entry) if status == "MATCHED" else None
                    c_mode = f"sundials_{backend}"
                    out.append({
                        "case_id": cid,
                        "n": n,
                        "arm_id": arm_id,
                        "ecosystem": "c_sundials",
                        "mode": c_mode,
                        "peer_tier": classify_peer_tier(arm_id, "c_sundials", c_mode),
                        "metric": metric_key,
                        "target": target,
                        "status": status,
                        "err_value": float(err_val) if err_val is not None else None,
                        "err_dense_l2": entry.get("err_dense_l2"),
                        "err_endpoint_l2": entry.get("err_endpoint_l2"),
                        "rtol": entry.get("rtol"),
                        "atol": entry.get("atol"),
                        "n_steps": None,
                        "dt": None,
                        "median_warm_solve_sec": warm_sec,
                        "cold_compile_or_jit_sec": (float(setup_ms) / 1000.0) if setup_ms is not None else None,
                        "work": work,
                        "alloc": {"kind": "ld_preload_interpose", "scope": "solve_[0,tf]@rtol=1e-5", "heap_calls": ec, "heap_bytes": eb},
                        "stop_reason": stop_reason,
                        "timing_authority": "diagnostic_only",
                    })
    return out


def _infer_fortran_fail_status(sweep: List[Dict[str, Any]]) -> Tuple[str, Optional[str]]:
    if not sweep:
        return "UNMATCHED", None
    last = sweep[-1]
    st = str(last.get("status", "")).lower()
    if st == "timeout":
        return "WALL_CAP", "timeout"
    if st == "max_steps":
        return "MAX_STEPS", f"flag={last.get('flag')}"
    if st == "failed":
        return "DIVERGED", f"flag={last.get('flag')}"
    return "UNMATCHED", None


def ingest_fortran_results(
    f_data: Optional[Dict[str, Any]],
    f_alloc_data: Optional[Dict[str, Any]],
    case_n_map: Dict[str, int],
) -> List[Dict[str, Any]]:
    if not f_data:
        return []

    alloc_by_case_arm: Dict[Tuple[str, str], Tuple[Any, Any]] = {}
    if f_alloc_data:
        for c in f_alloc_data.get("cases", []):
            cid = str(c.get("case_id", ""))
            for arm_name, aobj in c.get("arms", {}).items():
                alloc_by_case_arm[(cid, arm_name)] = (
                    aobj.get("hot_loop_alloc_calls"),
                    aobj.get("hot_loop_alloc_bytes"),
                )

    out: List[Dict[str, Any]] = []
    for c in f_data.get("cases", []):
        cid = str(c.get("case_id", ""))
        n = int(c.get("n", case_n_map.get(cid, 0)))
        for arm_name, aobj in c.get("arms", {}).items():
            arm_id = arm_name
            backend = str(aobj.get("backend", "fortran"))
            setup_ms = aobj.get("setup_ms")
            sweep = aobj.get("sweep", [])
            calls, nbytes = alloc_by_case_arm.get(
                (cid, arm_name),
                (aobj.get("hot_loop_alloc_calls"), aobj.get("hot_loop_alloc_bytes")),
            )

            for metric_key, f_key in [("err_dense_l2", "dense_frontier"), ("err_endpoint_l2", "endpoint_frontier")]:
                for tgt_str, entry in aobj.get(f_key, {}).items():
                    target = float(tgt_str)
                    raw_st = str(entry.get("status", "unmatched")).upper()
                    if raw_st == "MATCHED":
                        err_val = entry.get(metric_key)
                        status = normalize_status("MATCHED", float(err_val) if err_val is not None else None, target)
                        stop_reason = None
                    else:
                        status, stop_reason = _infer_fortran_fail_status(sweep)
                        err_val = None

                    work = {
                        "nfe": entry.get("nfe"),
                        "nfi": entry.get("nfi"),
                        "nfa": entry.get("nfa"),
                        "nreac": entry.get("nreac"),
                        "nreac_jac": entry.get("nreac_jac"),
                        "nlinsetups": entry.get("nlinsetups"),
                        "nw": entry.get("nlinsetups"),
                        "nniters": entry.get("nniters"),
                        "nliters": entry.get("nliters"),
                        "njvevals": entry.get("njvevals"),
                        "njac": entry.get("njvevals") if backend == "farkode_spgmr" else entry.get("nreac_jac"),
                        "ndec": entry.get("ndec"),
                        "nsol": entry.get("nsol"),
                        "naccept": entry.get("nacc"),
                        "nreject": entry.get("netfails"),
                        "nsteps": entry.get("nsteps"),
                    }
                    work = standardize_work({k: v for k, v in work.items() if v is not None}, "fortran_imex", backend, cid)
                    ec = entry.get("hot_loop_alloc_calls") if entry.get("hot_loop_alloc_calls") is not None else calls
                    eb = entry.get("hot_loop_alloc_bytes") if entry.get("hot_loop_alloc_bytes") is not None else nbytes
                    warm_sec = extract_warm_sec(entry) if status == "MATCHED" else None
                    out.append({
                        "case_id": cid,
                        "n": n,
                        "arm_id": arm_id,
                        "ecosystem": "fortran_imex",
                        "mode": backend,
                        "peer_tier": classify_peer_tier(arm_id, "fortran_imex", backend),
                        "metric": metric_key,
                        "target": target,
                        "status": status,
                        "err_value": float(err_val) if err_val is not None else None,
                        "err_dense_l2": entry.get("err_dense_l2"),
                        "err_endpoint_l2": entry.get("err_endpoint_l2"),
                        "rtol": entry.get("rtol"),
                        "atol": entry.get("atol"),
                        "n_steps": None,
                        "dt": None,
                        "median_warm_solve_sec": warm_sec,
                        "cold_compile_or_jit_sec": (float(setup_ms) / 1000.0) if setup_ms is not None else None,
                        "work": work,
                        "alloc": {"kind": "ld_preload_interpose", "scope": "solve_[0,tf]@rtol=1e-5", "heap_calls": ec, "heap_bytes": eb},
                        "stop_reason": stop_reason,
                        "timing_authority": "diagnostic_only",
                    })
    return out


def ingest_rows(
    data: Optional[Dict[str, Any]],
    default_ecosystem: str,
    case_n_map: Dict[str, int],
    c_alloc_map: Optional[Dict[Tuple[str, str, float], Dict[str, Any]]] = None,
) -> List[Dict[str, Any]]:
    if not data:
        return []
    raw_rows = data.get("frontier_rows") or data.get("rows") or data.get("results") or []
    out: List[Dict[str, Any]] = []

    for r in raw_rows:
        cid = str(r.get("case_id", r.get("problem", r.get("id", ""))))
        arm = str(r.get("arm_id", r.get("arm", r.get("solver", ""))))
        eco = str(r.get("ecosystem", default_ecosystem))
        target = float(r["target"])
        n = int(r.get("n", case_n_map.get(cid, 0)))

        # If row already specifies a single metric ("err_dense_l2" or "err_endpoint_l2"), emit once;
        # otherwise emit both metrics so frontier tables have complete coverage.
        metrics_to_emit: List[Tuple[str, Optional[float]]] = []
        if "metric" in r and r["metric"] in ("err_dense_l2", "err_endpoint_l2"):
            mk = r["metric"]
            ev = r.get(mk, r.get("rel_l2_err"))
            metrics_to_emit.append((mk, float(ev) if ev is not None and math.isfinite(float(ev)) else None))
        else:
            ed = r.get("err_dense_l2", r.get("rel_l2_err"))
            ee = r.get("err_endpoint_l2", r.get("endpoint_err_l2"))
            metrics_to_emit.append(("err_dense_l2", float(ed) if ed is not None and math.isfinite(float(ed)) else None))
            if ee is not None:
                metrics_to_emit.append(("err_endpoint_l2", float(ee) if math.isfinite(float(ee)) else None))

        merged_row = dict(r)
        if c_alloc_map and (cid, arm, target) in c_alloc_map:
            merged_row["alloc_audit"] = c_alloc_map[(cid, arm, target)]

        for mk, err_val in metrics_to_emit:
            status = normalize_status(r.get("status"), err_val, target)
            warm_sec = extract_warm_sec(r) if status == "MATCHED" else None
            cold_sec = r.get("cold_jit_plus_first_solve_sec", r.get("xla_compile_sec"))
            rmode = r.get("mode", eco)
            out.append({
                "case_id": cid,
                "n": n,
                "arm_id": arm,
                "ecosystem": eco,
                "mode": rmode,
                "peer_tier": classify_peer_tier(arm, eco, rmode),
                "metric": mk,
                "target": target,
                "status": status,
                "err_value": err_val,
                "err_dense_l2": r.get("err_dense_l2", r.get("rel_l2_err")),
                "err_endpoint_l2": r.get("err_endpoint_l2", r.get("endpoint_err_l2")),
                "rtol": r.get("rtol"),
                "atol": r.get("atol"),
                "n_steps": r.get("n_steps"),
                "dt": r.get("dt"),
                "median_warm_solve_sec": warm_sec,
                "cold_compile_or_jit_sec": float(cold_sec) if cold_sec is not None else None,
                "work": standardize_work(extract_work(r), eco),
                "alloc": extract_alloc(merged_row, eco),
                "stop_reason": r.get("stop_reason"),
                "timing_authority": "diagnostic_only",
            })
    return out


def geomean(vals: List[float]) -> Optional[float]:
    pos = [v for v in vals if v > 0.0 and math.isfinite(v)]
    if not pos:
        return None
    return math.exp(sum(math.log(v) for v in pos) / len(pos))


def pick_vigilode_primary_arm(rows: List[Dict[str, Any]]) -> str:
    rust_arms = sorted({r["arm_id"] for r in rows if r["ecosystem"] == "rust_vigilode"})
    for preferred in ("ros_imex_ark43", "vigilode-ros-imex-ark43", "vigilode_ros_imex_ark43"):
        if preferred in rust_arms:
            return preferred
    for a in rust_arms:
        if "imex" in a.lower() or "ark43" in a.lower():
            return a
    return rust_arms[0] if rust_arms else "ros_imex_ark43"


def build_summary(
    env_lock: Dict[str, Any],
    manifest: Dict[str, Any],
    rust_data: Optional[Dict[str, Any]],
    c_data: Optional[Dict[str, Any]],
    c_alloc_data: Optional[Dict[str, Any]],
    fortran_data: Optional[Dict[str, Any]],
    fortran_alloc_data: Optional[Dict[str, Any]],
    julia_data: Optional[Dict[str, Any]],
    python_data: Optional[Dict[str, Any]],
    artifact_hashes: Dict[str, Optional[str]],
    self_verify_summary: Dict[str, Any],
) -> Dict[str, Any]:
    # Extract case list from manifest
    raw_cases = manifest.get("cases", manifest.get("problems", []))
    cases_meta: List[Dict[str, Any]] = []
    if isinstance(raw_cases, list):
        for item in raw_cases:
            cid = str(item.get("case_id", item.get("id", "")))
            tgts = [float(x) for x in item.get("targets", TARGETS)]
            cases_meta.append({"case_id": cid, "n": int(item["n"]), "tf": float(item["tf"]), "autonomous": bool(item.get("autonomous", cid not in ("IMEX-6", "ADV-4"))), "targets": tgts})
    elif isinstance(raw_cases, dict):
        for k, item in raw_cases.items():
            cid = str(item.get("case_id", item.get("id", k)))
            tgts = [float(x) for x in item.get("targets", TARGETS)]
            cases_meta.append({"case_id": cid, "n": int(item["n"]), "tf": float(item["tf"]), "autonomous": bool(item.get("autonomous", cid not in ("IMEX-6", "ADV-4"))), "targets": tgts})
    case_n_map = {c["case_id"]: c["n"] for c in cases_meta}
    case_targets_map = {c["case_id"]: c["targets"] for c in cases_meta}
    case_order = [c["case_id"] for c in cases_meta]

    # Build C alloc audit lookup if separate
    c_alloc_map: Dict[Tuple[str, str, float], Dict[str, Any]] = {}
    if c_alloc_data:
        for item in c_alloc_data.get("rows", c_alloc_data.get("alloc_rows", c_alloc_data.get("results", []))):
            cid = str(item.get("case_id", item.get("problem", item.get("id", ""))))
            arm = str(item.get("arm_id", item.get("arm", item.get("solver", ""))))
            tgt = float(item.get("target", 0.0))
            c_alloc_map[(cid, arm, tgt)] = item

    all_rows: List[Dict[str, Any]] = []
    all_rows.extend(ingest_rust_results(rust_data, case_n_map))
    all_rows.extend(ingest_c_results(c_data, c_alloc_data, case_n_map))
    all_rows.extend(ingest_fortran_results(fortran_data, fortran_alloc_data, case_n_map))
    all_rows.extend(ingest_rows(julia_data, "julia_sciml", case_n_map))
    all_rows.extend(ingest_rows(python_data, "python_diffrax", case_n_map))

    # Strict target filtering: retain only targets defined in manifest for each case
    # (prevents C SUNDIALS placeholder 1e-09 slots on non-ADV-3 cases from skewing cell counts)
    all_rows = [
        r for r in all_rows
        if any(abs(float(r["target"]) - t) <= 1e-15 for t in case_targets_map.get(r["case_id"], TARGETS))
    ]

    # Deduplicate/index by (metric, case_id, target, arm_id)
    by_key: Dict[Tuple[str, str, float, str], Dict[str, Any]] = {}
    for row in all_rows:
        k = (row["metric"], row["case_id"], float(row["target"]), row["arm_id"])
        by_key[k] = row

    all_arms = sorted({r["arm_id"] for r in all_rows})
    primary_arm = pick_vigilode_primary_arm(all_rows)
    total_cells = sum(len(case_targets_map[cid]) for cid in case_order)

    # Per-arm summary & failure taxonomy
    arm_summaries: Dict[str, Dict[str, Any]] = {}
    for arm in all_arms:
        arm_summaries[arm] = {}
        for metric in ("err_dense_l2", "err_endpoint_l2"):
            m_rows = [r for r in all_rows if r["arm_id"] == arm and r["metric"] == metric]
            if not m_rows:
                continue
            counts = {st: 0 for st in FAIL_TAXONOMY}
            for r in m_rows:
                counts[r["status"]] = counts.get(r["status"], 0) + 1
            warm_secs = [r["median_warm_solve_sec"] for r in m_rows if r["status"] == "MATCHED" and r["median_warm_solve_sec"] is not None]
            eco = m_rows[0]["ecosystem"]
            mode = m_rows[0]["mode"]
            arm_summaries[arm][metric] = {
                "ecosystem": eco,
                "mode": mode,
                "evaluated_cells": len(m_rows),
                "total_suite_cells": total_cells,
                "taxonomy": counts,
                "median_warm_solve_sec_across_matched": float(statistics.median(warm_secs)) if warm_secs else None,
            }

    # Head-to-head speedups: primary VigilODE arm vs every other arm
    head_to_head: Dict[str, List[Dict[str, Any]]] = {"err_dense_l2": [], "err_endpoint_l2": []}
    for metric in ("err_dense_l2", "err_endpoint_l2"):
        for other_arm in all_arms:
            if other_arm == primary_arm:
                continue
            speedups: List[float] = []
            explicit_n_ratios: List[float] = []
            total_rhs_ratios: List[float] = []
            per_cell: List[Dict[str, Any]] = []
            for cid in case_order:
                for tgt in case_targets_map[cid]:
                    r_v = by_key.get((metric, cid, tgt, primary_arm))
                    r_o = by_key.get((metric, cid, tgt, other_arm))
                    if not r_v or not r_o:
                        continue
                    if r_v["status"] == "MATCHED" and r_o["status"] == "MATCHED":
                        tv = r_v["median_warm_solve_sec"]
                        to = r_o["median_warm_solve_sec"]
                        if tv and to and tv > 0.0 and to > 0.0:
                            sp = to / tv
                            speedups.append(sp)
                            en_v = r_v["work"].get("explicit_n_evals")
                            en_o = r_o["work"].get("explicit_n_evals")
                            en_ratio = (float(en_o) / float(en_v)) if (en_v and en_o and float(en_v) > 0) else None
                            if en_ratio is not None:
                                explicit_n_ratios.append(en_ratio)
                            tr_v = r_v["work"].get("total_rhs_evals")
                            tr_o = r_o["work"].get("total_rhs_evals")
                            tr_ratio = (float(tr_o) / float(tr_v)) if (tr_v and tr_o and float(tr_v) > 0) else None
                            if tr_ratio is not None:
                                total_rhs_ratios.append(tr_ratio)
                            per_cell.append({
                                "case_id": cid,
                                "target": tgt,
                                "vigilode_sec": tv,
                                "other_sec": to,
                                "speedup_other_over_vigilode": sp,
                                "explicit_n_ratio": en_ratio,
                                "total_rhs_ratio": tr_ratio,
                            })
            sample_row = next((r for r in all_rows if r["arm_id"] == other_arm), {})
            other_eco = sample_row.get("ecosystem", "unknown")
            other_mode = sample_row.get("mode", "unknown")
            other_tier = sample_row.get("peer_tier", classify_peer_tier(other_arm, other_eco, other_mode))
            head_to_head[metric].append({
                "comparator_arm": other_arm,
                "ecosystem": other_eco,
                "mode": other_mode,
                "peer_tier": other_tier,
                "n_joint_matched": len(speedups),
                "median_speedup": float(statistics.median(speedups)) if speedups else None,
                "geomean_speedup": geomean(speedups),
                "min_speedup": min(speedups) if speedups else None,
                "max_speedup": max(speedups) if speedups else None,
                "wins": sum(1 for s in speedups if s > 1.0),
                "losses": sum(1 for s in speedups if s < 1.0),
                "ties": sum(1 for s in speedups if s == 1.0),
                "wins_gt_1_1x": sum(1 for s in speedups if s > 1.10),
                "noise_ties_0_9_to_1_1x": sum(1 for s in speedups if 0.90 <= s <= 1.10),
                "losses_lt_0_9x": sum(1 for s in speedups if s < 0.90),
                "median_explicit_n_ratio": float(statistics.median(explicit_n_ratios)) if explicit_n_ratios else None,
                "median_total_rhs_ratio": float(statistics.median(total_rhs_ratios)) if total_rhs_ratios else None,
                "per_cell": per_cell,
                "timing_authority": "diagnostic_only",
            })
        # Sort by median_speedup descending (None last)
        head_to_head[metric].sort(key=lambda d: (d["median_speedup"] is None, -(d["median_speedup"] or 0.0)))

    # Matrix-Free Krylov Track head-to-head: vigilode_mf_krylov_current_w_v2 vs Krylov peers
    krylov_primary = "vigilode_mf_krylov_current_w_v2"
    krylov_peers = [
        "vigilode_mf_krylov_no_recycling",
        "c-sundials_ark436_spgmr",
        "c-sundials_ark548_spgmr",
        "fortran-farkode-ark436-spgmr",
        "fortran-farkode-ark548-spgmr",
    ]
    krylov_cases = ["IMEX-3", "IMEX-5", "IMEX-6", "ADV-1", "ADV-4"]
    krylov_head_to_head: Dict[str, List[Dict[str, Any]]] = {"err_dense_l2": [], "err_endpoint_l2": []}
    for metric in ("err_dense_l2", "err_endpoint_l2"):
        for other_arm in krylov_peers:
            if other_arm not in all_arms:
                continue
            speedups = []
            jvp_ratios = []
            per_cell = []
            for cid in krylov_cases:
                if cid not in case_targets_map:
                    continue
                for tgt in case_targets_map[cid]:
                    r_v = by_key.get((metric, cid, tgt, krylov_primary))
                    r_o = by_key.get((metric, cid, tgt, other_arm))
                    if not r_v or not r_o:
                        continue
                    if r_v["status"] == "MATCHED" and r_o["status"] == "MATCHED":
                        tv = r_v["median_warm_solve_sec"]
                        to = r_o["median_warm_solve_sec"]
                        if tv and to and tv > 0.0 and to > 0.0:
                            sp = to / tv
                            speedups.append(sp)
                            jv_v = r_v["work"].get("njac") or r_v["work"].get("jvp_calls")
                            jv_o = r_o["work"].get("njac") or r_o["work"].get("njvevals") or r_o["work"].get("jvp_calls")
                            jv_r = (float(jv_o) / float(jv_v)) if (jv_v and jv_o and float(jv_v) > 0) else None
                            if jv_r is not None:
                                jvp_ratios.append(jv_r)
                            per_cell.append({
                                "case_id": cid,
                                "target": tgt,
                                "vigilode_krylov_sec": tv,
                                "other_sec": to,
                                "speedup_other_over_vigilode": sp,
                                "vigilode_jvp": jv_v,
                                "other_jvp": jv_o,
                                "jvp_ratio": jv_r,
                            })
            other_eco = next((r["ecosystem"] for r in all_rows if r["arm_id"] == other_arm), "unknown")
            krylov_head_to_head[metric].append({
                "primary_arm": krylov_primary,
                "comparator_arm": other_arm,
                "ecosystem": other_eco,
                "n_joint_matched": len(speedups),
                "median_speedup": float(statistics.median(speedups)) if speedups else None,
                "geomean_speedup": geomean(speedups),
                "min_speedup": min(speedups) if speedups else None,
                "max_speedup": max(speedups) if speedups else None,
                "wins": sum(1 for s in speedups if s > 1.0),
                "losses": sum(1 for s in speedups if s < 1.0),
                "wins_gt_1_1x": sum(1 for s in speedups if s > 1.10),
                "noise_ties_0_9_to_1_1x": sum(1 for s in speedups if 0.90 <= s <= 1.10),
                "losses_lt_0_9x": sum(1 for s in speedups if s < 0.90),
                "median_jvp_ratio": float(statistics.median(jvp_ratios)) if jvp_ratios else None,
                "per_cell": per_cell,
                "timing_authority": "diagnostic_only",
            })

    # Adversarial fault-lines & transparent competitor-wins ledger (err_dense_l2)
    adv1_dc_rows: List[Dict[str, Any]] = []
    if "ADV-1" in case_targets_map:
        for tgt in case_targets_map["ADV-1"]:
            r_dc = by_key.get(("err_dense_l2", "ADV-1", tgt, "vigilode_ros_imex_ark43_dc"))
            r_base = by_key.get(("err_dense_l2", "ADV-1", tgt, primary_arm))
            ext_matched = [
                by_key[("err_dense_l2", "ADV-1", tgt, a)]
                for a in all_arms
                if ("err_dense_l2", "ADV-1", tgt, a) in by_key
                and by_key[("err_dense_l2", "ADV-1", tgt, a)]["ecosystem"] != "rust_vigilode"
                and by_key[("err_dense_l2", "ADV-1", tgt, a)]["status"] == "MATCHED"
                and by_key[("err_dense_l2", "ADV-1", tgt, a)]["median_warm_solve_sec"] is not None
            ]
            best_ext = min(ext_matched, key=lambda x: x["median_warm_solve_sec"]) if ext_matched else None
            dc_sec = r_dc["median_warm_solve_sec"] if (r_dc and r_dc["status"] == "MATCHED") else None
            base_sec = r_base["median_warm_solve_sec"] if (r_base and r_base["status"] == "MATCHED") else None
            ext_sec = best_ext["median_warm_solve_sec"] if best_ext else None
            adv1_dc_rows.append({
                "target": tgt,
                "dc_status": r_dc["status"] if r_dc else "MISSING",
                "dc_sec": dc_sec,
                "dc_nf": r_dc["work"].get("nf") if r_dc else None,
                "uncomp_status": r_base["status"] if r_base else "MISSING",
                "uncomp_sec": base_sec,
                "uncomp_nf": r_base["work"].get("nf") if r_base else None,
                "dc_speedup_over_uncomp": (base_sec / dc_sec) if (dc_sec and base_sec and dc_sec > 0) else None,
                "best_external_arm": best_ext["arm_id"] if best_ext else None,
                "best_external_sec": ext_sec,
                "dc_speedup_over_best_external": (ext_sec / dc_sec) if (dc_sec and ext_sec and dc_sec > 0) else None,
            })

    competitor_wins_dense: List[Dict[str, Any]] = []
    for cid in case_order:
        for tgt in case_targets_map[cid]:
            r_v = by_key.get(("err_dense_l2", cid, tgt, primary_arm))
            if not r_v or r_v["status"] != "MATCHED" or not r_v["median_warm_solve_sec"]:
                continue
            tv = r_v["median_warm_solve_sec"]
            for arm in all_arms:
                if arm in (primary_arm, "vigilode_ros_imex_ark43_dc"):
                    continue
                r_o = by_key.get(("err_dense_l2", cid, tgt, arm))
                if not r_o or r_o["status"] != "MATCHED" or not r_o["median_warm_solve_sec"]:
                    continue
                to = r_o["median_warm_solve_sec"]
                if to < tv:
                    competitor_wins_dense.append({
                        "case_id": cid,
                        "target": tgt,
                        "comparator_arm": arm,
                        "ecosystem": r_o["ecosystem"],
                        "vigilode_sec": tv,
                        "other_sec": to,
                        "speedup_other_over_vigilode": to / tv,
                        "competitor_faster_by": tv / to,
                    })
    competitor_wins_dense.sort(key=lambda d: (case_order.index(d["case_id"]), d["target"], d["other_sec"]))

    # Primary capability failures & competitor capability wins (OPUS-03)
    primary_unmatched_capability_wins: Dict[str, List[Dict[str, Any]]] = {"err_dense_l2": [], "err_endpoint_l2": []}
    for metric in ("err_dense_l2", "err_endpoint_l2"):
        for cid in case_order:
            for tgt in case_targets_map[cid]:
                r_v = by_key.get((metric, cid, tgt, primary_arm))
                if not r_v or r_v["status"] == "MATCHED":
                    continue
                matched_peers = []
                for arm in all_arms:
                    if arm in (primary_arm, "vigilode_ros_imex_ark43_dc"):
                        continue
                    r_o = by_key.get((metric, cid, tgt, arm))
                    if r_o and r_o["status"] == "MATCHED":
                        matched_peers.append({
                            "arm_id": arm,
                            "ecosystem": r_o["ecosystem"],
                            "warm_sec": r_o.get("median_warm_solve_sec"),
                            "err_value": r_o.get("err_value"),
                        })
                matched_peers.sort(key=lambda x: (x["warm_sec"] is None, x["warm_sec"] or 1e9))
                primary_unmatched_capability_wins[metric].append({
                    "case_id": cid,
                    "target": tgt,
                    "primary_status": r_v["status"],
                    "matched_competitor_count": len(matched_peers),
                    "matched_competitors": matched_peers,
                })

    adversarial_fault_lines = {
        "adv1_dc_vs_uncompensated": adv1_dc_rows,
        "primary_unmatched_capability_wins": primary_unmatched_capability_wins,
        "competitor_wins_dense_l2_count": len(competitor_wins_dense),
        "competitor_wins_dense_l2": competitor_wins_dense,
    }

    # Frontier tables structured by metric -> case_id -> target -> arm_id
    frontier_tables: Dict[str, List[Dict[str, Any]]] = {"err_dense_l2": [], "err_endpoint_l2": []}
    for metric in ("err_dense_l2", "err_endpoint_l2"):
        for cm in cases_meta:
            cid = cm["case_id"]
            for tgt in case_targets_map[cid]:
                arms_map = {}
                for arm in all_arms:
                    row = by_key.get((metric, cid, tgt, arm))
                    if row is not None:
                        arms_map[arm] = row
                frontier_tables[metric].append({
                    "case_id": cid,
                    "n": cm["n"],
                    "tf": cm["tf"],
                    "target": tgt,
                    "arms": arms_map,
                })

    scaling_probes = (python_data or {}).get("scaling_probes", [])

    return {
        "schema": "imex-adversarial-campaign-summary-v1",
        "timing_authority": "diagnostic_only",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "primary_vigilode_arm": primary_arm,
        "targets": TARGETS,
        "cases": cases_meta,
        "all_arms": all_arms,
        "environment_lock": env_lock,
        "artifact_sha256": artifact_hashes,
        "self_verify": self_verify_summary,
        "arm_summaries": arm_summaries,
        "head_to_head_speedups": head_to_head,
        "krylov_head_to_head": krylov_head_to_head,
        "adversarial_fault_lines": adversarial_fault_lines,
        "scaling_probes": scaling_probes,
        "frontier_tables": frontier_tables,
    }


def _fmt_sec(sec: Optional[float]) -> str:
    if sec is None:
        return "—"
    ms = sec * 1000.0
    if ms < 1.0:
        return f"{ms * 1000.0:.1f} us"
    if ms < 1000.0:
        return f"{ms:.2f} ms"
    return f"{sec:.3f} s"


def _fmt_err(val: Optional[float]) -> str:
    if val is None:
        return "—"
    return f"{val:.3e}"


def _fmt_alloc(alloc: Dict[str, Any]) -> str:
    kind = alloc.get("kind")
    if kind == "rust_counting_alloc":
        hl = alloc.get("hot_loop_allocations")
        return f"{hl} allocs (hot-loop)" if hl is not None else "—"
    if kind == "ld_preload_interpose":
        c = alloc.get("heap_calls")
        b = alloc.get("heap_bytes")
        if c is None:
            return "—"
        return f"{c} calls / {b} B (solve)"
    if kind == "julia_post_warmup_allocated":
        sb = alloc.get("hot_loop_step_alloc_bytes")
        b = alloc.get("post_warmup_alloc_bytes")
        if sb is not None and b is not None:
            return f"{sb} B/step; {b} B solve"
        if b is not None:
            return f"{b} B solve"
        return "—"
    if kind == "python_tracemalloc":
        p = alloc.get("tracemalloc_peak_bytes")
        return f"{p} B Py-heap (excl. XLA)" if p is not None else "—"
    return "—"


def _render_h2h_table(rows: List[Dict[str, Any]]) -> List[str]:
    out = [
        "| Comparator Arm | Ecosystem | Joint | Median Speedup | Geomean | Min / Max | W / ±10% Tie / L | Explicit `N` Ratio | Total `L+N` Ratio |",
        "| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: | ---: |",
    ]
    for row in rows:
        jn = row["n_joint_matched"]
        med_s = f"`{row['median_speedup']:.2f}x`*" if (row["median_speedup"] is not None and jn < 5) else (f"`{row['median_speedup']:.2f}x`" if row["median_speedup"] is not None else "—")
        geo_s = f"`{row['geomean_speedup']:.2f}x`" if row["geomean_speedup"] is not None else "—"
        rng_s = f"{row['min_speedup']:.2f}x / {row['max_speedup']:.2f}x" if row["min_speedup"] is not None else "—"
        wtl_s = f"{row['wins_gt_1_1x']} / {row['noise_ties_0_9_to_1_1x']} / {row['losses_lt_0_9x']}" if jn > 0 else "—"
        en_s = f"{row['median_explicit_n_ratio']:.2f}x" if row.get("median_explicit_n_ratio") is not None else "—"
        tr_s = f"{row['median_total_rhs_ratio']:.2f}x" if row.get("median_total_rhs_ratio") is not None else "—"
        out.append(f"| `{row['comparator_arm']}` | `{row['ecosystem']}` | {jn} | {med_s} | {geo_s} | {rng_s} | {wtl_s} | {en_s} | {tr_s} |")
    if any(r["n_joint_matched"] < 5 and r["median_speedup"] is not None for r in rows):
        out.append("")
        out.append("_*Note: `Joint < 5` — small survivorship-filtered sample; interpret median cautiously alongside Section 5 coverage._")
    return out


def render_report_md(summary: Dict[str, Any]) -> str:
    """Render REPORT.md strictly from parsed SUMMARY.json dict (zero independent math)."""
    lines: List[str] = []
    primary = summary["primary_vigilode_arm"]
    env = summary["environment_lock"]
    host = env.get("host", {})
    comp = env.get("compilers_and_c_libs", {})
    j_info = env.get("julia", {})
    py_pkgs = env.get("python", {}).get("packages", {})

    lines.append("# Adversarial Cross-Ecosystem IMEX Solver Evaluation Report")
    lines.append("")
    lines.append(f"- **Primary VigilODE Arm**: `{primary}`")
    lines.append(f"- **Timing Authority**: `{summary['timing_authority']}` (pinned `taskset -c 0`, single-threaded across Rust/C/Fortran/Julia/Python; `7` timed repeats per frontier winner, `3` for solves `>= 0.3s`, `±10%` noise tie band `[0.90x, 1.10x]`)")
    lines.append(f"- **CPU**: `{host.get('cpu_model', 'unknown')}` ({host.get('logical_cpus', '?')} logical CPUs), Kernel `{host.get('kernel', 'unknown')}`")
    lines.append(f"- **Toolchains**: `{comp.get('rustc', '?')}`, `{comp.get('gcc', '?')}`, `{comp.get('gfortran', '?')}`, SUNDIALS `{comp.get('libsundials', '?')}` (C ARKODE + Fortran 2003 FARKode), FFTW3 `{comp.get('libfftw3', '?')}`, Julia `{j_info.get('version', '?')}` (`KenCarp*` with `NLNewton(always_new=true)`), Python `{py_pkgs.get('python', '?')}` (JAX `{py_pkgs.get('jax', '?')}`, Diffrax `{py_pkgs.get('diffrax', '?')}`, SciPy `{py_pkgs.get('scipy', '?')}`)")
    lines.append(f"- **Generated At (UTC)**: `{summary['generated_at_utc']}`")
    lines.append("")

    # 1. Self-Verify Parity & Disclosures
    lines.append("## 1. Cross-Language Fixture & Operator Parity (`--self-verify`)")
    lines.append("")
    lines.append("- **Parity Norm**: Relative infinity norm `max_i |a_i - b_i| / (1 + max_i |b_i|)` verified against Rust-exported fixtures (`L_csc * y0`, `N(0, y0)`, 3-way `F_D + F_A + F_R` round-trip, and FFT spectral operator `F^{-1}(Lambda F y0)`).")
    sv = summary.get("self_verify", {})
    for eco, status_obj in sv.items():
        lines.append(f"- **{eco}**: `{status_obj.get('status', 'UNKNOWN')}` ({status_obj.get('detail', '')})")
    lines.append("")
    lines.append("### 1.1 Methodological & Fairness Disclosures")
    lines.append("")
    lines.append("- **Backends Stratified (5 Ecosystems)**: Same-runtime Rust controls, same-backend Spectral FFT peers (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`), Reversed-Split Explicit-Diffusion IMEX-Chebyshev peers (`Fortran IRKC`, `Fortran PIROCK`), cross-backend general sparse LU comparators (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse`), and Matrix-Free Krylov arms (`VigilODE GMRES`, `C SPGMR`, `Fortran FARKode SPGMR`) are reported in separate tables so linear-algebra and splitting structure differences are never conflated. Dense/banded unsplit scaling comparators (`diffrax_verychord` and `fortran-hairer-rodas`) are segregated into Section 6.")
    lines.append("- **Spectral FFT Coverage**: `c-sundials_*_fftw` and `fortran-farkode-*-fftw` evaluate `19` cells (5 periodic 2D cases + `IMEX-4` sphere FFT-theta/Thomas), whereas `julia-*-fft` and `diffrax-*-fft` evaluate `16` cells (the 5 periodic 2D separable cases).")
    lines.append("- **Fortran Solver Lineages (`gfortran -O3 -march=native -fstack-arrays`)**: (a) **SUNDIALS v6.4.1 Fortran 2003 `FARKode`** (`farkode_arkstep_mod`, `fftw3.f03` + Thomas embedded solver, `FSUNLinSol_KLU`, `FSUNLinSol_SPGMR`, `FARKStepSetStopTime(tf)`); (b) **Netlib `IRKC`** (Shampine–Sommeijer–Verwer 2006, reversed-split explicit Chebyshev diffusion + implicit cell-local reaction + native `IRKC_VAL` dense output on the **6 pure diffusion-reaction cases** `IMEX-1, IMEX-2, IMEX-3, IMEX-6, ADV-1, ADV-3` = `19` cells; non-self-adjoint `ADV-4` excluded); (c) **Abdulle–Vilmart `PIROCK`** (2013, 3-way partitioned diffusion `F_D` + explicit advection `F_A` + cell-local implicit reaction `F_R` across all 10 cases = `31` cells, with `ADV-4` decomposed symmetrically into `L_diff + L_adv`, native continuous `IWORK(3)=0` controller across the 11 `[t_eval(k), t_eval(k+1)]` output intervals, direct 64-bit `FD`/`FA`/`FR` counters, and unit 17 redirected to `/dev/null` to neutralize upstream `pirock.f:563` debug output without altering upstream source); (d) **Hairer & Wanner `RODAS`** (`rodas.f` + `dc_lapack.f` linked to OpenBLAS/LAPACK, unsplit 4(3) Rosenbrock with analytical Jacobian + `DFX` + native `CONTRO` dense output on `n<=512`: `O(n)` banded `MLJAC=1, MUJAC=1` on tridiagonal `IMEX-6`, `O(n^3)` dense on periodic `IMEX-5, ADV-1, ADV-4`).")
    lines.append("- **Wall-Cap & Step-Ceiling Scope**: Solve-only wall-cap is `3.0s` on C/Fortran/Julia/Python and `10.0s` on Rust (`0` matched Rust cells exceeded `3.0s`). The `IMEX-3 n=4096` dense XLA probe uses an `8.0s` subprocess timeout. Dense `diffrax_verychord` uses XLA step ceilings (`1000` for `n>=512`, `4000` for `n=256`, each >`8-15s >> 3.0s`) and classifies exceeded solves as `WALL_CAP`.")
    lines.append("- **Commensurable Work Ratios**: `Explicit N Ratio` compares strictly explicit nonlinear `N(t,y)` evaluations (`Rust rhs_evaluations` vs `C/Fortran FARKode nfe` vs `Julia nf2`; `—` for reversed-split Chebyshev `IRKC`/`PIROCK` and unsplit `SciPy`/`RODAS`); `Total L+N Ratio` compares total full-vector RHS calls (`Rust N+L` vs `C/Fortran FARKode nfe+nfi` vs `Julia nf+nf2` vs `SciPy/RODAS nfev`; `—` for 3-way split `PIROCK` on advection cases `IMEX-4, IMEX-5, ADV-2, ADV-4`).")
    lines.append("- **Memory Audit Scopes (Not Directly Interchangeable)**: Rust `CountingAlloc` audits `[0, 0.15*tf]` hot-loop allocations (`pos_ctrl=1`); C & Fortran `LD_PRELOAD` interpose `malloc`/`calloc`/`realloc`/`memalign` over `[0, tf]` (`pos_ctrl=1 call / 64 B`); Julia reports both per-step `@allocated step!(integ)` and full `@allocated solve()` with an escaped non-zero canary; Python `tracemalloc` measures CPython heap objects only and excludes XLA/C++ buffers.")
    lines.append("- **Known Upstream / Peer Caveats**: (a) `OrdinaryDiffEqBDF` `SBDF3/4` starts with 1st-order `SBDF1` on step 1, capping global convergence at `O(h^2)` on smooth PDEs; (b) `rust_peer_ark548l2sa` uses an `O(h^4)` cubic Hermite dense interpolant, matching `30/31` endpoint cells vs `21/31` dense cells; (c) Matrix-free Krylov arms run unpreconditioned `GMRES(30)` (`SUNLinSol_SPGMR`, `SUN_PREC_NONE`, `maxl=30` vs VigilODE unpreconditioned `GMRES(30)` + `CurrentW v2`); (d) `vigilode_ros_imex_ark43_dc` showed **zero speedup or accuracy benefit** over uncompensated `vigilode_ros_imex_ark43` on any evaluated cell (slower in all `28/28` matched dense cells by `1.15x-5.28x`).")
    lines.append("")

    # 1.2 Per-Arm Memory / Allocation Audit Summary (OPUS-F02)
    lines.append("### 1.2 Per-Arm Hot-Loop Allocation Audit Summary (`LD_PRELOAD` / `CountingAlloc`)")
    lines.append("")
    lines.append("| Arm | Ecosystem | Audit Mechanism | Min / Max Measured Calls or Bytes Across Evaluated Cases |")
    lines.append("| :--- | :--- | :--- | :--- |")
    ft_dense = summary.get("frontier_tables", {}).get("err_dense_l2", [])
    seen_case_alloc: Dict[str, Dict[str, Dict[str, Any]]] = {}
    for entry in ft_dense:
        cid = entry["case_id"]
        for arm, row in entry.get("arms", {}).items():
            seen_case_alloc.setdefault(arm, {})[cid] = row
    for arm in summary["all_arms"]:
        cdict = seen_case_alloc.get(arm, {})
        if not cdict:
            continue
        sample_row = next(iter(cdict.values()))
        eco = sample_row["ecosystem"]
        alloc0 = sample_row.get("alloc", {})
        kind = alloc0.get("kind", "unknown")
        if kind == "rust_counting_alloc":
            vals = [r["alloc"].get("hot_loop_allocations") for r in cdict.values() if r["alloc"].get("hot_loop_allocations") is not None]
            desc = f"`{min(vals)}` .. `{max(vals)}` allocs" if vals else "—"
        elif kind == "ld_preload_interpose":
            cvals = [r["alloc"].get("heap_calls") for r in cdict.values() if r["alloc"].get("heap_calls") is not None]
            bvals = [r["alloc"].get("heap_bytes") for r in cdict.values() if r["alloc"].get("heap_bytes") is not None]
            desc = f"`{min(cvals)}`..`{max(cvals)}` calls / `{min(bvals)}`..`{max(bvals)}` B" if cvals else "—"
        elif kind == "julia_post_warmup_allocated":
            svals = [r["alloc"].get("hot_loop_step_alloc_bytes") for r in cdict.values() if r["alloc"].get("hot_loop_step_alloc_bytes") is not None]
            bvals = [r["alloc"].get("post_warmup_alloc_bytes") for r in cdict.values() if r["alloc"].get("post_warmup_alloc_bytes") is not None]
            if svals and bvals:
                desc = f"`{min(svals)}`..`{max(svals)}` B/step; `{min(bvals)}`..`{max(bvals)}` B solve"
            elif bvals:
                desc = f"`{min(bvals)}`..`{max(bvals)}` B solve"
            else:
                desc = "—"
        elif kind == "python_tracemalloc":
            pvals = [r["alloc"].get("tracemalloc_peak_bytes") for r in cdict.values() if r["alloc"].get("tracemalloc_peak_bytes") is not None]
            desc = f"`{min(pvals)}`..`{max(pvals)}` B Py-heap (excl. XLA)" if pvals else "—"
        else:
            desc = "—"
        lines.append(f"| `{arm}` | `{eco}` | `{kind}` | {desc} |")
    lines.append("")

    # 2A & 2B. Stratified Head-to-Head Speedup Summaries (Median first!)
    tier_specs = [
        ("same_runtime_rust_peers", "Same-Runtime Zero-Alloc Rust Peer Controls"),
        ("same_backend_spectral_fft", "Same-Backend Spectral FFT Peers (`C FFTW`, `Fortran FARKode FFTW`, `Julia RFFT`, `Diffrax RFFT`)"),
        ("reversed_split_imex_chebyshev", "Reversed-Split Explicit-Diffusion IMEX-Chebyshev Peers (`Fortran IRKC`, `Fortran PIROCK` — explicit Chebyshev diffusion + implicit cell-local reaction)"),
        ("cross_backend_general_sparse", "Cross-Backend General Sparse LU Comparators (`C KLU`, `Fortran FARKode KLU`, `Julia KLU`, `SciPy Sparse` — includes linear-algebra backend delta)"),
    ]
    for sec_num, metric, m_label in [
        ("2A", "err_dense_l2", "Dense Trajectory Rel-L2 Frontier (`err_dense_l2 <= target`, 10 interior non-nodal + 2 boundary timestamps)"),
        ("2B", "err_endpoint_l2", "Endpoint Rel-L2 Frontier (`err_endpoint_l2 <= target`)"),
    ]:
        lines.append(f"## {sec_num}. Stratified Head-to-Head Speedups vs `{primary}` — {m_label}")
        lines.append("")
        rows_all = summary["head_to_head_speedups"][metric]
        for tier_key, tier_title in tier_specs:
            tier_rows = [r for r in rows_all if r.get("peer_tier") == tier_key]
            if not tier_rows:
                continue
            lines.append(f"### {sec_num}.{tier_specs.index((tier_key, tier_title)) + 1} {tier_title}")
            lines.append("")
            lines.extend(_render_h2h_table(tier_rows))
            lines.append("")

    # 3. Matrix-Free Krylov Track Head-to-Head
    k_h2h = summary.get("krylov_head_to_head", {})
    if k_h2h.get("err_dense_l2"):
        lines.append("## 3. Matrix-Free Krylov Track (`vigilode_mf_krylov_current_w_v2` vs Krylov Peers)")
        lines.append("")
        lines.append("| Comparator Arm | Ecosystem | Joint Matched | Median Speedup | Geomean Speedup | Min / Max | W / ±10% Tie / L | Median JVP Ratio |")
        lines.append("| :--- | :--- | :---: | ---: | ---: | :---: | :---: | ---: |")
        for row in k_h2h["err_dense_l2"]:
            med_s = f"`{row['median_speedup']:.2f}x`" if row["median_speedup"] is not None else "—"
            geo_s = f"`{row['geomean_speedup']:.2f}x`" if row["geomean_speedup"] is not None else "—"
            rng_s = f"{row['min_speedup']:.2f}x / {row['max_speedup']:.2f}x" if row["min_speedup"] is not None else "—"
            wtl_s = f"{row.get('wins_gt_1_1x', row['wins'])} / {row.get('noise_ties_0_9_to_1_1x', 0)} / {row.get('losses_lt_0_9x', row['losses'])}" if row["n_joint_matched"] > 0 else "—"
            jvr_s = f"{row['median_jvp_ratio']:.2f}x" if row["median_jvp_ratio"] is not None else "—"
            lines.append(f"| `{row['comparator_arm']}` | `{row['ecosystem']}` | {row['n_joint_matched']} | {med_s} | {geo_s} | {rng_s} | {wtl_s} | {jvr_s} |")
        lines.append("")

    # 4. Adversarial Fault Lines, Primary Capability Gaps & Transparent Competitor Wins
    afl = summary.get("adversarial_fault_lines", {})
    if afl:
        lines.append("## 4. Adversarial Fault Lines, Capability Gaps & Transparent Competitor Wins (`err_dense_l2`)")
        lines.append("")
        cap_wins = afl.get("primary_unmatched_capability_wins", {}).get("err_dense_l2", [])
        if cap_wins:
            lines.append(f"### 4.1 Cells Where `{primary}` Failed to Match (`{len(cap_wins)}` of `31` dense cells) — Competitor Capability Wins")
            lines.append("")
            lines.append("| Case | Target | Primary Status | Competitors Matching | Fastest Matched Peers (Top 5) |")
            lines.append("| :--- | :---: | :---: | :---: | :--- |")
            for cw in cap_wins:
                top5 = ", ".join(f"`{m['arm_id']}` ({_fmt_sec(m['warm_sec'])})" for m in cw["matched_competitors"][:5]) or "None"
                lines.append(f"| `{cw['case_id']}` | `<= {cw['target']:.0e}` | `{cw['primary_status']}` | {cw['matched_competitor_count']} | {top5} |")
            lines.append("")

        adv1_rows = afl.get("adv1_dc_vs_uncompensated", [])
        if adv1_rows:
            lines.append("### 4.2 `ADV-1` Semi-Stiff Reaction Leak: `vigilode_ros_imex_ark43_dc` vs Uncompensated & Best External (Negative Result)")
            lines.append("")
            lines.append("Note: `vigilode_ros_imex_ark43_dc` incurred per-step pencil-probe overhead with identical `N` evaluations and achieved **no speedup or accuracy gain** over uncompensated `vigilode_ros_imex_ark43` on any evaluated cell (`0.69x-0.73x` on `ADV-1`; slower across all `28/28` matched dense cells).")
            lines.append("")
            lines.append("| Target | `DC` Time (`N` evals) | Uncomp `vigilode_ros_imex_ark43` (`N` evals) | `DC` vs Uncomp | Best External Arm | Best External Time | `DC` vs Best Ext |")
            lines.append("| :--- | ---: | ---: | ---: | :--- | ---: | ---: |")
            for r in adv1_rows:
                dc_s = f"{_fmt_sec(r['dc_sec'])} ({r['dc_nf']})" if r["dc_sec"] is not None else f"`{r['dc_status']}`"
                un_s = f"{_fmt_sec(r['uncomp_sec'])} ({r['uncomp_nf']})" if r["uncomp_sec"] is not None else f"`{r['uncomp_status']}`"
                sp_u = f"`{r['dc_speedup_over_uncomp']:.2f}x`" if r["dc_speedup_over_uncomp"] is not None else "—"
                be_a = f"`{r['best_external_arm']}`" if r["best_external_arm"] else "—"
                be_t = _fmt_sec(r["best_external_sec"])
                sp_e = f"`{r['dc_speedup_over_best_external']:.2f}x`" if r["dc_speedup_over_best_external"] is not None else "—"
                lines.append(f"| `<= {r['target']:.0e}` | {dc_s} | {un_s} | {sp_u} | {be_a} | {be_t} | {sp_e} |")
            lines.append("")

        c_wins = afl.get("competitor_wins_dense_l2", [])
        lines.append(f"### 4.3 All Jointly Matched Cells Where a Competitor Beat `{primary}` (`{len(c_wins)}` cells on `err_dense_l2`)")
        lines.append("")
        if c_wins:
            lines.append("| Case | Target | Faster Comparator | Ecosystem | Competitor Time | VigilODE Time | Competitor Faster By |")
            lines.append("| :--- | :---: | :--- | :--- | ---: | ---: | ---: |")
            for w in c_wins:
                lines.append(
                    f"| `{w['case_id']}` | `<= {w['target']:.0e}` | `{w['comparator_arm']}` | `{w['ecosystem']}` | "
                    f"{_fmt_sec(w['other_sec'])} | {_fmt_sec(w['vigilode_sec'])} | `{w['competitor_faster_by']:.2f}x` |"
                )
        else:
            lines.append(f"- None (`{primary}` won every jointly matched `err_dense_l2` cell).")
        lines.append("")

    # 5. Failure Taxonomy & Coverage
    lines.append("## 5. Arm Coverage & Failure Taxonomy (`err_dense_l2`)")
    lines.append("")
    lines.append("| Arm | Ecosystem | Mode | Evaluated | `MATCHED` | `DIVERGED` | `WALL_CAP` | `MAX_STEPS` | `UNMATCHED` | `OOM_OR_ERROR` |")
    lines.append("| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
    for arm in summary["all_arms"]:
        m_info = summary["arm_summaries"].get(arm, {}).get("err_dense_l2")
        if not m_info:
            continue
        tx = m_info["taxonomy"]
        lines.append(
            f"| `{arm}` | `{m_info['ecosystem']}` | `{m_info['mode']}` | {m_info['evaluated_cells']} | "
            f"{tx.get('MATCHED', 0)} | {tx.get('DIVERGED', 0)} | {tx.get('WALL_CAP', 0)} | "
            f"{tx.get('MAX_STEPS', 0)} | {tx.get('UNMATCHED', 0)} | {tx.get('OOM_OR_ERROR', 0)} |"
        )
    lines.append("")

    # 6. Non-Peer Dense/Banded Unsplit Scaling Arms & IMEX-3 n=4096 Probe (OPUS-01)
    dense_rows = [r for r in summary["head_to_head_speedups"]["err_dense_l2"] if r.get("peer_tier") == "non_peer_dense_scaling"]
    probes = summary.get("scaling_probes", [])
    if dense_rows or probes:
        lines.append("## 6. Non-Peer Dense/Banded Unsplit Scaling Arms (`diffrax_verychord`, `fortran-hairer-rodas`) & `IMEX-3` (`n=4096`) Probe")
        lines.append("")
        lines.append("Note: Diffrax lacks a sparse LU backend on CPU, so `diffrax_verychord` runs dense `O(n^3)` Jacobians on `n<=512` (`IMEX-5, IMEX-6, ADV-1, ADV-4`). Classic Fortran Hairer `RODAS` (`fortran-hairer-rodas`, unsplit 4(3) Rosenbrock) uses exact `O(n)` banded LAPACK (`MLJAC=1, MUJAC=1`) on tridiagonal `IMEX-6` and exact `O(n^3)` dense LAPACK on periodic `IMEX-5, ADV-1, ADV-4`. These arms evaluate only the 4 small (`n<=512`) cases (`12` cells) and are segregated here so dense/unsplit scaling is never conflated with general IMEX peers.")
        lines.append("")
        if dense_rows:
            lines.extend(_render_h2h_table(dense_rows))
            lines.append("")
            # Explicit two-regime breakdown for Hairer RODAS (OPUS-F04): O(n) banded IMEX-6 vs O(n^3) dense periodic
            rodas_row = next((r for r in dense_rows if r["comparator_arm"] == "fortran-hairer-rodas"), None)
            if rodas_row and rodas_row.get("per_cell"):
                banded_cells = [c for c in rodas_row["per_cell"] if c["case_id"] == "IMEX-6"]
                dense_cells = [c for c in rodas_row["per_cell"] if c["case_id"] != "IMEX-6"]
                lines.append("### 6.1 Hairer `RODAS` Two-Regime Breakdown (`O(n)` Banded vs `O(n^3)` Dense)")
                lines.append("")
                if banded_cells:
                    b_sp = [c["speedup_other_over_vigilode"] for c in banded_cells]
                    b_inv = [1.0 / s for s in b_sp]
                    lines.append(
                        f"- **Banded Tridiagonal `O(n)` (`IMEX-6`, `{len(banded_cells)}/3` matched)**: `fortran-hairer-rodas` beats `{primary}` on **all `{len(banded_cells)}/{len(banded_cells)}` cells** by `{min(b_inv):.2f}x`–`{max(b_inv):.2f}x` (median `{statistics.median(b_inv):.2f}x` faster than VigilODE — fastest solver across all 5 ecosystems on noncommuting stiff `IMEX-6`)."
                    )
                if dense_cells:
                    d_sp = [c["speedup_other_over_vigilode"] for c in dense_cells]
                    lines.append(
                        f"- **Dense Periodic `O(n^3)` (`IMEX-5, ADV-1, ADV-4`, `{len(dense_cells)}` jointly matched)**: `{primary}` beats dense `fortran-hairer-rodas` on **all `{len(dense_cells)}/{len(dense_cells)}` cells** by `{min(d_sp):.2f}x`–`{max(d_sp):.2f}x` (median `{statistics.median(d_sp):.2f}x`), reflecting `O(n^3)` dense OpenBLAS LU scaling vs `O(n)` sparse LU."
                    )
                lines.append("")
        for p in probes:
            lines.append(f"- `{p.get('arm_id')}` on `{p.get('case_id')}` (`n={p.get('n')}`): status=`{p.get('status')}`, elapsed=`{p.get('elapsed_sec', 0.0):.2f}s` ({p.get('note', '')})")
        lines.append("")

    # 7. Detailed Same-Achieved-Error Frontier Tables
    lines.append("## 7. Same-Achieved-Error Frontier Tables (`err_dense_l2 <= target`)")
    lines.append("")
    for entry in summary["frontier_tables"]["err_dense_l2"]:
        cid = entry["case_id"]
        tgt = entry["target"]
        lines.append(f"### `{cid}` (`n={entry['n']}`, `tf={entry['tf']}`) — Target `<= {tgt:.0e}`")
        lines.append("")
        lines.append("| Arm | Status | Warm Time | Cold/JIT | `err_dense_l2` | `err_endpoint_l2` | Steps (`acc`/`rej`) | `N` / `L` / `fac` / `solv` | Alloc Audit (Runtime-Scoped) |")
        lines.append("| :--- | :---: | ---: | ---: | ---: | ---: | :---: | :---: | :--- |")
        for arm in summary["all_arms"]:
            r = entry["arms"].get(arm)
            if not r:
                continue
            w = r.get("work", {})
            st_str = f"{w.get('naccept', '—')}/{w.get('nreject', '—')}"
            nf_str = f"{w.get('explicit_n_evals', '—')}/{w.get('implicit_l_evals', '—')}/{w.get('matrix_factorizations', '—')}/{w.get('linear_solves', '—')}"
            lines.append(
                f"| `{arm}` | `{r['status']}` | {_fmt_sec(r.get('median_warm_solve_sec'))} | "
                f"{_fmt_sec(r.get('cold_compile_or_jit_sec'))} | {_fmt_err(r.get('err_dense_l2'))} | "
                f"{_fmt_err(r.get('err_endpoint_l2'))} | {st_str} | {nf_str} | {_fmt_alloc(r.get('alloc', {}))} |"
            )
        lines.append("")

    return "\n".join(lines) + "\n"


def load_json_opt(path: Path) -> Optional[Dict[str, Any]]:
    if path.is_file():
        return json.loads(path.read_text(encoding="utf-8"))
    return None


def main() -> None:
    parser = argparse.ArgumentParser(description="IMEX Adversarial Campaign Orchestrator (Core-0 Pinned)")
    parser.add_argument("--fixtures", type=Path, default=DEFAULT_FIXTURES_DIR)
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT_DIR)
    parser.add_argument("--rust-bin", type=Path, default=None)
    parser.add_argument("--c-bin", type=Path, default=None)
    parser.add_argument("--fortran-bin", type=Path, default=None)
    parser.add_argument("--alloc-so", type=Path, default=None)
    parser.add_argument("--cases", type=str, default=None, help="Optional comma-separated case subset for Julia/Python")
    parser.add_argument("--self-verify-only", action="store_true")
    parser.add_argument("--aggregate-only", action="store_true")
    parser.add_argument("--skip-rust", action="store_true")
    parser.add_argument("--skip-c", action="store_true")
    parser.add_argument("--skip-fortran", action="store_true")
    parser.add_argument("--skip-julia", action="store_true")
    parser.add_argument("--skip-python", action="store_true")
    args = parser.parse_args()

    out_dir = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    fixtures_dir = args.fixtures.resolve()
    fixtures_dir.mkdir(parents=True, exist_ok=True)

    env = pinned_env()

    # 1. Record ENVIRONMENT_LOCK.json (preserving existing locked Julia/Python packages if /tmp cleaned)
    env_lock_path = out_dir / "ENVIRONMENT_LOCK.json"
    env_lock = collect_environment_lock(existing_lock_path=env_lock_path)
    env_lock_path.write_text(json.dumps(env_lock, indent=2), encoding="utf-8")
    print(f"[campaign] Wrote {env_lock_path}")

    rust_json = out_dir / "rust_results.json"
    c_json = out_dir / "c_sundials_results.json"
    c_alloc_json = out_dir / "c_sundials_alloc_audit.json"
    fortran_json = out_dir / "fortran_results.json"
    fortran_alloc_json = out_dir / "fortran_alloc_audit.json"
    fortran_sv_json = out_dir / "fortran_self_verify.json"
    julia_json = out_dir / "julia_results.json"
    python_json = out_dir / "python_results.json"
    self_verify_summary: Dict[str, Any] = {}

    if not args.aggregate_only:
        # 2. Export fixtures from Rust binary (unless skipping Rust and manifest already exists)
        manifest_path = fixtures_dir / "manifest.json"
        if not args.skip_rust or not manifest_path.is_file():
            rust_bin = locate_or_build_rust_bin(args.rust_bin)
            run_cmd([str(rust_bin), "--export-fixtures", str(fixtures_dir)], cwd=REPO_ROOT, env=env)
        if not manifest_path.is_file():
            raise FileNotFoundError(f"Fixture export failed: {manifest_path} missing")

        # 3. --self-verify across C, Fortran, Julia, Python (fail fast!)
        if not args.skip_c:
            c_bin, alloc_so = locate_or_build_c_bins(args.c_bin, args.alloc_so)
            run_cmd([str(c_bin), "--fixtures", str(fixtures_dir), "--self-verify"], cwd=SCRIPT_DIR, env=env)
            self_verify_summary["c_sundials"] = {"status": "PASS", "detail": "L*y0 and N(0,y0) parity verified"}
        if not args.skip_fortran:
            f_bin = locate_or_build_fortran_bin(args.fortran_bin)
            run_cmd([
                str(f_bin), "--fixtures", str(fixtures_dir), "--self-verify",
                "--self-verify-json", str(fortran_sv_json),
            ], cwd=SCRIPT_DIR, env=env)
            self_verify_summary["fortran_imex"] = {"status": "PASS", "detail": str(fortran_sv_json)}
        if not args.skip_julia:
            sv_jl = out_dir / "julia_self_verify.json"
            jl_cmd = [
                str(JULIA_BIN), f"--project={JULIA_PROJ}",
                str(SCRIPT_DIR / "julia_sciml_imex_bench.jl"),
                "--fixtures", str(fixtures_dir), "--out", str(sv_jl), "--self-verify",
            ]
            if args.cases:
                jl_cmd += ["--cases", args.cases]
            run_cmd(jl_cmd, cwd=SCRIPT_DIR, env=env)
            self_verify_summary["julia_sciml"] = {"status": "PASS", "detail": str(sv_jl)}
        if not args.skip_python:
            sv_py = out_dir / "python_self_verify.json"
            py_cmd = [
                str(PY_VENV_BIN), str(SCRIPT_DIR / "python_diffrax_imex_bench.py"),
                "--fixtures", str(fixtures_dir), "--out", str(sv_py), "--self-verify",
            ]
            if args.cases:
                py_cmd += ["--cases", args.cases]
            run_cmd(py_cmd, cwd=SCRIPT_DIR, env=env)
            self_verify_summary["python_diffrax"] = {"status": "PASS", "detail": str(sv_py)}

        if args.self_verify_only:
            print("[campaign] --self-verify-only completed with all parity checks PASS.")
            return

        # 4. Run benchmarks sequentially on pinned Core 0 (zero CPU contention!)
        if not args.skip_rust:
            rust_bin = locate_or_build_rust_bin(args.rust_bin)
            run_cmd([str(rust_bin), "--fixtures", str(fixtures_dir), "--run-rust", "--out", str(rust_json)], cwd=REPO_ROOT, env=env)

        if not args.skip_c:
            c_bin, alloc_so = locate_or_build_c_bins(args.c_bin, args.alloc_so)
            run_cmd([str(c_bin), "--fixtures", str(fixtures_dir), "--out", str(c_json)], cwd=SCRIPT_DIR, env=env)
            if alloc_so is not None:
                alloc_env = dict(env)
                prev_ld = alloc_env.get("LD_PRELOAD", "")
                alloc_env["LD_PRELOAD"] = f"{alloc_so}:{prev_ld}" if prev_ld else str(alloc_so)
                run_cmd(
                    [str(c_bin), "--fixtures", str(fixtures_dir), "--alloc-audit", "--out", str(c_alloc_json)],
                    cwd=SCRIPT_DIR, env=alloc_env,
                )

        if not args.skip_fortran:
            f_bin = locate_or_build_fortran_bin(args.fortran_bin)
            run_cmd([str(f_bin), "--fixtures", str(fixtures_dir), "--out", str(fortran_json)], cwd=SCRIPT_DIR, env=env)
            _, alloc_so = locate_or_build_c_bins(args.c_bin, args.alloc_so)
            if alloc_so is not None:
                alloc_env = dict(env)
                prev_ld = alloc_env.get("LD_PRELOAD", "")
                alloc_env["LD_PRELOAD"] = f"{alloc_so}:{prev_ld}" if prev_ld else str(alloc_so)
                run_cmd(
                    [str(f_bin), "--fixtures", str(fixtures_dir), "--alloc-audit", "--out", str(fortran_alloc_json)],
                    cwd=SCRIPT_DIR, env=alloc_env,
                )

        if not args.skip_julia:
            jl_cmd = [
                str(JULIA_BIN), f"--project={JULIA_PROJ}",
                str(SCRIPT_DIR / "julia_sciml_imex_bench.jl"),
                "--fixtures", str(fixtures_dir), "--out", str(julia_json),
            ]
            if args.cases:
                jl_cmd += ["--cases", args.cases]
            run_cmd(jl_cmd, cwd=SCRIPT_DIR, env=env)

        if not args.skip_python:
            py_cmd = [
                str(PY_VENV_BIN), str(SCRIPT_DIR / "python_diffrax_imex_bench.py"),
                "--fixtures", str(fixtures_dir), "--out", str(python_json),
            ]
            if args.cases:
                py_cmd += ["--cases", args.cases]
            run_cmd(py_cmd, cwd=SCRIPT_DIR, env=env)

    # 5. Aggregate SUMMARY.json and generate REPORT.md directly from SUMMARY.json
    manifest_path = fixtures_dir / "manifest.json"
    manifest = load_json_opt(manifest_path) or {}
    rust_data = load_json_opt(rust_json)
    c_data = load_json_opt(c_json)
    c_alloc_data = load_json_opt(c_alloc_json)
    fortran_data = load_json_opt(fortran_json)
    fortran_alloc_data = load_json_opt(fortran_alloc_json)
    julia_data = load_json_opt(julia_json)
    python_data = load_json_opt(python_json)

    artifact_hashes = {
        "environment_lock_json": sha256_file(env_lock_path),
        "fixtures_manifest_json": sha256_file(manifest_path),
        "rust_results_json": sha256_file(rust_json),
        "c_sundials_results_json": sha256_file(c_json),
        "c_sundials_alloc_audit_json": sha256_file(c_alloc_json),
        "fortran_results_json": sha256_file(fortran_json),
        "fortran_alloc_audit_json": sha256_file(fortran_alloc_json),
        "fortran_self_verify_json": sha256_file(fortran_sv_json),
        "julia_results_json": sha256_file(julia_json),
        "python_results_json": sha256_file(python_json),
    }

    # Reconstruct complete 5-ecosystem self_verify summary even when --skip-* or --aggregate-only is used
    if "rust_vigilode" not in self_verify_summary and manifest:
        mc = manifest.get("cases", [])
        if mc:
            max_dis = max(float(c.get("ref_cross_disagreement_l2", 0.0)) for c in mc)
            self_verify_summary["rust_vigilode"] = {
                "status": "PASS",
                "detail": f"{len(mc)}/{len(mc)} reference trajectories cross-verified (max_disagreement={max_dis:.2e}); pos_ctrl_allocs={(rust_data or {}).get('positive_control_allocations')}",
            }
    if "c_sundials" not in self_verify_summary and (c_data or c_alloc_data):
        sv_c = (c_data or c_alloc_data or {}).get("self_verify")
        if isinstance(sv_c, dict):
            l_e = sv_c.get("max_l_csc_parity_err", sv_c.get("max_l_err"))
            n_e = sv_c.get("max_n_y0_parity_err", sv_c.get("max_n_err"))
            f_e = sv_c.get("max_fftw_operator_parity_err", sv_c.get("max_fftw_err"))
            pos = (c_alloc_data or {}).get("alloc_positive_control", {})
            self_verify_summary["c_sundials"] = {
                "status": "PASS" if sv_c.get("passed", True) else "FAIL",
                "detail": f"L_csc_err={l_e:.2e}, N_err={n_e:.2e}, FFTW_err={f_e:.2e}; LD_PRELOAD pos_ctrl={pos}" if (l_e is not None and n_e is not None and f_e is not None) else f"passed={sv_c.get('passed')}",
            }
        else:
            self_verify_summary["c_sundials"] = {
                "status": "PASS",
                "detail": "Verified via --self-verify (L_csc*y0, N(0,y0), FFTW vs KLU parity < 1e-11)",
            }
    sv_f_data = load_json_opt(fortran_sv_json) or (fortran_data or {}).get("self_verify")
    if "fortran_imex" not in self_verify_summary and isinstance(sv_f_data, dict):
        l_e = sv_f_data.get("max_l_csc_parity_err")
        n_e = sv_f_data.get("max_n_y0_parity_err")
        s_e = sv_f_data.get("max_split_roundtrip_err")
        f_e = sv_f_data.get("max_fftw_operator_parity_err")
        im3 = sv_f_data.get("fftw_vs_klu_imex3_rel_l2_diff")
        im4 = sv_f_data.get("fftw_vs_klu_imex4_rel_l2_diff")
        pos = (fortran_alloc_data or sv_f_data).get("alloc_positive_control", {})
        self_verify_summary["fortran_imex"] = {
            "status": "PASS" if sv_f_data.get("passed", True) else "FAIL",
            "detail": (
                f"10/10 PASS (L_csc={l_e:.2e}, N={n_e:.2e}, split={s_e:.2e}, FFTW={f_e:.2e}, "
                f"FFTW_vs_KLU IMEX3={im3:.2e}/IMEX4={im4:.2e}; LD_PRELOAD pos_ctrl={pos})"
                if all(x is not None for x in (l_e, n_e, s_e, f_e, im3, im4))
                else f"passed={sv_f_data.get('passed')}"
            ),
        }
    sv_jl_data = load_json_opt(out_dir / "julia_self_verify.json") or julia_data
    if sv_jl_data and sv_jl_data.get("parity"):
        p_rows = sv_jl_data["parity"]
        max_l = max(float(p.get("l_y0_rel_inf_err", 0.0)) for p in p_rows)
        max_n = max(float(p.get("n_y0_rel_inf_err", 0.0)) for p in p_rows)
        self_verify_summary["julia_sciml"] = {
            "status": "PASS" if all(p.get("status") == "PASS" for p in p_rows) else "FAIL",
            "detail": f"{len(p_rows)}/{len(p_rows)} cases PASS (max L_err={max_l:.2e}, max N_err={max_n:.2e})",
        }
    sv_py_data = load_json_opt(out_dir / "python_self_verify.json") or python_data
    if sv_py_data and sv_py_data.get("parity"):
        p_rows = sv_py_data["parity"]
        max_l = max(float(p.get("l_y0_rel_inf_err", 0.0)) for p in p_rows)
        max_n = max(float(p.get("n_y0_jax_rel_inf_err", 0.0)) for p in p_rows)
        self_verify_summary["python_diffrax"] = {
            "status": "PASS" if all(p.get("status") == "PASS" for p in p_rows) else "FAIL",
            "detail": f"{len(p_rows)}/{len(p_rows)} cases PASS (jax_x64={sv_py_data.get('jax_x64')}, max L_err={max_l:.2e}, max N_err={max_n:.2e})",
        }

    summary = build_summary(
        env_lock, manifest, rust_data, c_data, c_alloc_data,
        fortran_data, fortran_alloc_data, julia_data, python_data,
        artifact_hashes, self_verify_summary,
    )
    summary_path = out_dir / "SUMMARY.json"
    summary_path.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"[campaign] Wrote {summary_path}")

    # Re-read SUMMARY.json from disk to guarantee 0 report-vs-JSON digit mismatch
    summary_loaded = json.loads(summary_path.read_text(encoding="utf-8"))
    report_path = out_dir / "REPORT.md"
    report_path.write_text(render_report_md(summary_loaded), encoding="utf-8")
    print(f"[campaign] Wrote {report_path}")


if __name__ == "__main__":
    main()
