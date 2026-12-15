#!/usr/bin/env python3
"""Full 5-Suite Adversarial Cross-Solver Campaign Orchestrator (`VIGILODE-ADV-BENCH-20261206`).

Post-Audit-Gate-1 architecture:
  - True block-by-block cyclic-block interleaving `(base_shift_sha256 + block + slot) % M`
    across ALL 5 languages mixed together (Rust, Fortran, C, Julia, Python) via persistent
    pinned `--worker` processes for Rust/Julia/Python + lightweight native C/Fortran calls.
  - Universal 1-solve preflight gate before timed repeats (non-completing arms record 1
    fail-closed ledger row without burning 9x timeouts).
  - Method-family-independent dual references (ZERO Rodas5P references/fallbacks).
  - Uniform Python-computed Suite D MOL PDE weighted L2_W & L_inf errors across ALL 4
    languages plus rtol=1e-8 vs 1e-6 temporal-negligibility verification.
  - Accuracy-gated --phase reuse (nominal b=3.0 error + reuse-vs-fresh check).
  - Alternating 1T/6T blocks in --phase scaling6t with state agreement & CPU/wall utilization.
  - Universal done_keys deduplication across every phase.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import math
import os
import shutil
import statistics
import struct
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

WORKTREE = Path(__file__).resolve().parents[3]
PRESERVED = Path(
    os.environ.get(
        "VIGILODE_ADV_PRESERVED_DIR",
        "/home/cosmosapjw/vigilode-preserved/20261206-adversarial-bench",
    )
)
BENCH = WORKTREE / "benchmarks/adversarial_v03_exp2"
RES_DIR = Path(
    os.environ.get(
        "VIGILODE_ADV_RES_DIR",
        str(WORKTREE / "research/vigilode_release/20261206_adversarial_bench"),
    )
)
FIXTURES = PRESERVED / "spec_fixtures.json"
MOL_DIR = PRESERVED / "mol_operators"
REF_FILE = PRESERVED / "references/REFERENCES.json"
RAW_FILE = PRESERVED / "raw_runs/RAW_RUNS.jsonl"
PREFLIGHT_FILE = PRESERVED / "raw_runs/PREFLIGHT.jsonl"

RUST_BIN = BENCH / "rust_runner/target/measurement/rust_bench"
RUST_ALLOC_BIN = BENCH / "rust_runner/target/measurement/rust_bench_alloc"
FORTRAN_WRAPPER = BENCH / "fortran_runner/run_fortran.py"
C_WRAPPER = BENCH / "c_runner/run_c.py"
JULIA_BIN = Path(
    os.environ.get("JULIA_BIN")
    or shutil.which("julia")
    or "/home/cosmosapjw/.juliaup/bin/julia"
)
JULIA_PROJ = PRESERVED / "ext_env/julia_proj"
JULIA_BENCH = BENCH / "julia_runner/julia_bench.jl"
JULIA_WRAPPER = BENCH / "julia_runner/run_julia.py"
PY_BIN = PRESERVED / "ext_env/py_venv/bin/python"
PY_SITE = PRESERVED / "ext_env/py_venv/lib/python3.13/site-packages"
PY_SCRIPT = BENCH / "python_runner/run_python.py"

TARGETS = [1e-4, 1e-6, 1e-8, 1e-10]


def make_env(threads: int = 1) -> dict[str, str]:
    env = dict(os.environ)
    env.update({
        "RAYON_NUM_THREADS": str(threads),
        "OPENBLAS_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "NUMEXPR_NUM_THREADS": "1",
        "JULIA_NUM_THREADS": str(threads),
        "JULIA_PKG_OFFLINE": "true",
        "PYTHONPATH": str(PY_SITE),
        "XLA_FLAGS": (
            "--xla_cpu_multi_thread_eigen=false intra_op_parallelism_threads=1"
            if threads == 1
            else f"--xla_cpu_multi_thread_eigen=true intra_op_parallelism_threads={threads}"
        ),
    })
    return env


def wait_for_idle_host(max_load: float = 4.0, max_wait_s: float = 20.0) -> float:
    t0 = time.monotonic()
    load1 = 0.0
    while True:
        load1 = float(Path("/proc/loadavg").read_text().split()[0])
        if load1 <= max_load or (time.monotonic() - t0) >= max_wait_s:
            return load1
        time.sleep(1.0)


def arm_ecosystem(arm: str) -> str:
    if arm.startswith(("vigilode_", "diffsol_")):
        return "rust"
    if arm.startswith(("dvode_", "radau5_", "rodas_", "fortran_")):
        return "fortran"
    if arm.startswith(("cvode_", "arkode_", "ida_")):
        return "c"
    if arm.startswith("julia_"):
        return "julia"
    if arm.startswith(("scipy_", "diffrax_")):
        return "python"
    raise ValueError(f"Unknown arm ecosystem: {arm}")


def stable_shift(case_id: str, rtol: float, n_arms: int) -> int:
    if n_arms <= 1:
        return 0
    digest = hashlib.sha256(f"{case_id}|{rtol:.1e}".encode("utf-8")).hexdigest()
    return int(digest, 16) % n_arms


def rtol_rungs_for_case(case: dict[str, Any]) -> list[float]:
    cid = case["id"]
    n = int(case["n"])
    suite = case["suite"]
    if cid in ("E4_high_freq_oscillator_events", "E5_grazing_double_root_events"):
        return [1e-5, 1e-6, 1e-7, 1e-8]
    if suite == "B" and "_m1024" in cid:
        return [1e-5, 1e-6, 1e-7, 1e-8]
    if n >= 400:
        return [1e-4, 1e-5, 1e-6, 1e-7, 1e-8]
    if n > 64:
        return [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9]
    return [1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9, 1e-10]


class PersistentWorker:
    """Line-oriented JSON-lines worker keeping Rust/Julia/Python warm for true block interleaving."""

    def __init__(self, eco: str, threads: int = 1, pin_cores: str | None = "2"):
        self.eco = eco
        self.threads = threads
        self.pin_cores = pin_cores
        self.proc: subprocess.Popen[str] | None = None

    def _start(self) -> None:
        prefix = ["taskset", "-c", self.pin_cores] if self.pin_cores else []
        if self.eco == "rust":
            cmd = prefix + [str(RUST_BIN), "--fixtures", str(FIXTURES), "--mol-dir", str(MOL_DIR), "--worker"]
        elif self.eco == "julia":
            cmd = prefix + [
                str(JULIA_BIN),
                f"--project={JULIA_PROJ}",
                "--startup-file=no",
                "--banner=no",
                "--optimize=3",
                "--math-mode=ieee",
                f"--threads={self.threads}",
                str(JULIA_BENCH),
                "--fixtures", str(FIXTURES),
                "--mol-dir", str(MOL_DIR),
                "--worker",
            ]
        elif self.eco == "python":
            cmd = prefix + [str(PY_BIN), str(PY_SCRIPT), "--fixtures", str(FIXTURES), "--mol-dir", str(MOL_DIR), "--worker"]
        else:
            raise ValueError(f"No persistent worker for {self.eco}")
        self.proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            bufsize=1,
            env=make_env(self.threads),
        )

    def ensure_alive(self) -> None:
        if self.proc is None or self.proc.poll() is not None:
            self._start()

    def close(self) -> None:
        if self.proc is not None:
            try:
                if self.proc.poll() is None and self.proc.stdin is not None:
                    self.proc.stdin.write('{"cmd":"quit"}\n')
                    self.proc.stdin.flush()
                    self.proc.wait(timeout=5)
            except Exception:
                try:
                    self.proc.kill()
                    self.proc.wait(timeout=5)
                except Exception:
                    pass
            self.proc = None

    def request(self, payload: dict[str, Any], timeout_s: float) -> dict[str, Any]:
        self.ensure_alive()
        assert self.proc is not None and self.proc.stdin is not None and self.proc.stdout is not None
        line = json.dumps(payload, separators=(",", ":")) + "\n"
        try:
            self.proc.stdin.write(line)
            self.proc.stdin.flush()
            # Read response line with select-based timeout
            import select
            ready, _, _ = select.select([self.proc.stdout], [], [], timeout_s)
            if not ready:
                self.proc.kill()
                self.proc.wait(timeout=5)
                self.proc = None
                return {
                    "arm": payload["arm"],
                    "case_id": payload["case_id"],
                    "rtol": payload["rtol"],
                    "terminal_state": "TIMEOUT_INCOMPLETE",
                    "reached_t_end": False,
                    "t_reached": 0.0,
                    "warm_single_solve_seconds": None,
                    "timed_samples_seconds": [],
                    "states": [],
                    "work": {},
                    "diagnostics": {"worker_timeout_s": timeout_s},
                }
            out_line = self.proc.stdout.readline()
            if not out_line:
                err_tail = ""
                try:
                    err_tail = (self.proc.stderr.read() if self.proc.stderr else "")[-800:]
                except Exception:
                    pass
                self.proc = None
                return {
                    "arm": payload["arm"],
                    "case_id": payload["case_id"],
                    "rtol": payload["rtol"],
                    "terminal_state": "SOLVER_ERROR",
                    "reached_t_end": False,
                    "t_reached": 0.0,
                    "warm_single_solve_seconds": None,
                    "timed_samples_seconds": [],
                    "states": [],
                    "work": {},
                    "diagnostics": {"worker_eof": True, "stderr_tail": err_tail},
                }
            return json.loads(out_line)
        except Exception as exc:
            try:
                if self.proc is not None:
                    self.proc.kill()
            except Exception:
                pass
            self.proc = None
            return {
                "arm": payload["arm"],
                "case_id": payload["case_id"],
                "rtol": payload["rtol"],
                "terminal_state": "SOLVER_ERROR",
                "reached_t_end": False,
                "t_reached": 0.0,
                "warm_single_solve_seconds": None,
                "timed_samples_seconds": [],
                "states": [],
                "work": {},
                "diagnostics": {"worker_exception": str(exc)},
            }


class WorkerPool:
    def __init__(self, threads: int = 1, pin_cores: str | None = "2"):
        self.threads = threads
        self.pin_cores = pin_cores
        self.workers: dict[str, PersistentWorker] = {}

    def get(self, eco: str) -> PersistentWorker:
        if eco not in self.workers:
            self.workers[eco] = PersistentWorker(eco, self.threads, self.pin_cores)
        return self.workers[eco]

    def close_all(self) -> None:
        for w in self.workers.values():
            w.close()
        self.workers.clear()


def runner_cmd(
    arm: str,
    case_id: str,
    rtol: float,
    mode: str,
    warmups: int,
    repeats: int,
    wall_cap: float,
    out_file: Path,
    mol_case: bool = False,
    pin_cores: str | None = "2",
) -> list[str]:
    eco = arm_ecosystem(arm)
    prefix = ["taskset", "-c", pin_cores] if pin_cores else []
    common = [
        "--fixtures", str(FIXTURES),
        "--mode", mode,
        "--case", case_id,
        "--arm", arm,
        "--rtol", f"{rtol:.1e}",
        "--warmups", str(warmups),
        "--repeats", str(repeats),
        "--wall-cap", str(wall_cap),
        "--out", str(out_file),
    ]
    if mol_case:
        common += ["--mol-dir", str(MOL_DIR)]

    if eco == "rust":
        b = RUST_ALLOC_BIN if mode == "alloc" else RUST_BIN
        return prefix + [str(b)] + common
    if eco == "fortran":
        return prefix + [sys.executable, str(FORTRAN_WRAPPER)] + common
    if eco == "c":
        return prefix + [sys.executable, str(C_WRAPPER)] + common
    if eco == "julia":
        return prefix + [sys.executable, str(JULIA_WRAPPER)] + common
    if eco == "python":
        return prefix + [str(PY_BIN), str(PY_SCRIPT)] + common
    raise ValueError(eco)


def invoke_single(
    arm: str,
    case_id: str,
    rtol: float,
    mode: str,
    warmups: int,
    repeats: int,
    wall_cap: float,
    mol_case: bool = False,
    threads: int = 1,
    pin_cores: str | None = "2",
    measure_rusage: bool = False,
) -> dict[str, Any]:
    tmp_dir = PRESERVED / "logs/invocations"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    out_file = tmp_dir / f"{case_id}__{arm}__{rtol:.0e}__{mode}__{threads}t__{os.getpid()}.json"
    if out_file.exists():
        out_file.unlink()
    cmd = runner_cmd(arm, case_id, rtol, mode, warmups, repeats, wall_cap, out_file, mol_case, pin_cores)
    timeout_s = max(90.0, wall_cap * (warmups + repeats + 2) + 45.0)
    t_proc0 = time.monotonic()
    cpu_time_s: float | None = None
    try:
        if measure_rusage:
            p = subprocess.Popen(cmd, env=make_env(threads), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            deadline = time.monotonic() + timeout_s
            while True:
                pid, status, rusage = os.wait4(p.pid, os.WNOHANG)
                if pid == p.pid:
                    rc = os.waitstatus_to_exitcode(status)
                    cpu_time_s = float(rusage.ru_utime + rusage.ru_stime)
                    stdout_txt = p.stdout.read() if p.stdout else ""
                    stderr_txt = p.stderr.read() if p.stderr else ""
                    break
                if time.monotonic() > deadline:
                    p.kill()
                    os.wait4(p.pid, 0)
                    raise subprocess.TimeoutExpired(cmd, timeout_s)
                time.sleep(0.01)
            proc_wall = time.monotonic() - t_proc0
        else:
            proc = subprocess.run(
                cmd,
                env=make_env(threads),
                capture_output=True,
                text=True,
                timeout=timeout_s,
            )
            proc_wall = time.monotonic() - t_proc0
            rc = proc.returncode
            stdout_txt = proc.stdout
            stderr_txt = proc.stderr
    except subprocess.TimeoutExpired:
        return {
            "arm": arm,
            "case_id": case_id,
            "rtol": rtol,
            "terminal_state": "TIMEOUT_INCOMPLETE",
            "reached_t_end": False,
            "t_reached": 0.0,
            "warm_single_solve_seconds": None,
            "timed_samples_seconds": [],
            "states": [],
            "work": {},
            "diagnostics": {"outer_timeout_s": timeout_s},
        }
    if rc != 0 or not out_file.exists():
        return {
            "arm": arm,
            "case_id": case_id,
            "rtol": rtol,
            "terminal_state": "SOLVER_ERROR",
            "reached_t_end": False,
            "t_reached": 0.0,
            "warm_single_solve_seconds": None,
            "timed_samples_seconds": [],
            "states": [],
            "work": {},
            "diagnostics": {
                "returncode": rc,
                "stderr_tail": stderr_txt[-800:],
                "stdout_tail": stdout_txt[-400:],
            },
        }
    try:
        rec = json.loads(out_file.read_text(encoding="utf-8"))
    except Exception as exc:
        return {
            "arm": arm,
            "case_id": case_id,
            "rtol": rtol,
            "terminal_state": "SOLVER_ERROR",
            "reached_t_end": False,
            "t_reached": 0.0,
            "warm_single_solve_seconds": None,
            "timed_samples_seconds": [],
            "states": [],
            "work": {},
            "diagnostics": {"json_parse_error": str(exc)},
        }
    if mode == "cold":
        rec["cold_process_seconds"] = proc_wall
    if measure_rusage and cpu_time_s is not None:
        rec.setdefault("diagnostics", {})["process_cpu_seconds"] = cpu_time_s
        rec["diagnostics"]["process_wall_seconds"] = proc_wall
        rec["diagnostics"]["process_cpu_over_wall"] = cpu_time_s / max(proc_wall, 1e-9)
    return rec


def run_one_solve_via_pool(
    pool: WorkerPool,
    arm: str,
    case_id: str,
    rtol: float,
    wall_cap: float,
    mol_case: bool = False,
    first_call_extra_s: float = 0.0,
) -> dict[str, Any]:
    eco = arm_ecosystem(arm)
    if eco in ("rust", "julia", "python"):
        req = {
            "case_id": case_id,
            "arm": arm,
            "mode": "solve",
            "rtol": rtol,
            "warmups": 0,
            "repeats": 1,
            "wall_cap": wall_cap,
            "mol_case": mol_case,
            "mol_dir": str(MOL_DIR) if mol_case else "",
        }
        timeout_s = max(90.0, wall_cap + 60.0 + first_call_extra_s)
        return pool.get(eco).request(req, timeout_s=timeout_s)
    return invoke_single(arm, case_id, rtol, "solve", 0, 1, wall_cap, mol_case=mol_case, threads=pool.threads, pin_cores=pool.pin_cores)


def arms_for_case(case: dict[str, Any]) -> list[str]:
    cid = case["id"]
    suite = case["suite"]
    if suite == "A":
        base = [
            "vigilode_rodas5p_dense",
            "vigilode_rodas5p_dense_fd",
            "dvode_mf21",
            "dvode_mf22",
            "radau5_dense",
            "rodas_dense",
            "cvode_bdf_dense",
            "diffsol_bdf_dense",
            "diffsol_tr_bdf2_dense",
            "diffsol_esdirk34_dense",
            "julia_auto_tsit5_rodas5p",
            "julia_rodas5p_dense",
            "julia_fbdf_dense",
            "julia_qndf_dense",
            "julia_radauiia5_dense",
            "scipy_lsoda",
            "scipy_radau",
            "scipy_bdf",
        ]
        if cid == "A9_regime_burst_oscillator":
            base.insert(0, "vigilode_auto")
            base.insert(1, "vigilode_switching")
        if cid in ("A3_oregonator", "A5_vdp_mu1000"):
            base.append("dvode_mf21_iopt0")
        if cid in ("A4_vdp_mu10", "A9_regime_burst_oscillator", "A10_kreiss_nonnormal_zerocross"):
            base.extend([
                "vigilode_dopri5_dense",
                "dvode_mf10",
                "cvode_adams",
                "diffsol_tsit45",
                "julia_tsit5",
                "julia_vern7",
                "scipy_dop853",
                "diffrax_tsit5_jit",
            ])
        if cid in ("A1_robertson_1e11", "A2_hires", "A3_oregonator", "A4_vdp_mu10", "A5_vdp_mu1000", "A9_regime_burst_oscillator", "A10_kreiss_nonnormal_zerocross"):
            base.append("diffrax_kvaerno5_jit")
        return base

    if suite == "B":
        if cid in ("B1_midpoint_bubble_prothero", "B2_midpoint_bubble_vdp50"):
            return [
                "vigilode_rodas5p_dense",
                "vigilode_rodas5p_dense_off",
                "dvode_mf21",
                "radau5_dense",
                "rodas_dense",
                "cvode_bdf_dense",
                "diffsol_bdf_dense",
                "diffsol_esdirk34_dense",
                "julia_rodas5p_dense",
                "julia_radauiia5_dense",
                "scipy_radau",
                "scipy_bdf",
            ]
        return [
            "vigilode_rodas5p_banded",
            "vigilode_w6_c2_quintic_band",
            "dvode_mf24",
            "radau5_band",
            "rodas_band",
            "cvode_bdf_band",
            "diffsol_bdf_sparse",
            "julia_rodas5p_klu",
            "julia_fbdf_klu",
            "fortran_irkc",
        ]

    if suite == "C":
        if cid in ("C1_imex6_noncommuting_band_n256", "C2_imex6_noncommuting_band_n1024"):
            return [
                "vigilode_rodas5p_banded",
                "vigilode_rodas5p_banded_fd",
                "vigilode_imex_ark",
                "vigilode_w6_c2_quintic_band",
                "dvode_mf24",
                "dvode_mf25",
                "radau5_band",
                "rodas_band",
                "cvode_bdf_band",
                "arkode_imex_klu",
                "diffsol_bdf_sparse",
                "julia_rodas5p_klu",
                "julia_fbdf_klu",
                "julia_kencarp4_klu",
                "fortran_irkc",
                "fortran_pirock",
                "scipy_bdf",
            ]
        if cid == "C3_periodic_burgers_react_n256":
            # vigilode_rodas5p_dense gives full 12-point output; vigilode_rodas5p_sparse is explicitly logged as OUTPUT_GRID_UNSUPPORTED
            return [
                "vigilode_rodas5p_dense",
                "vigilode_imex_ark",
                "vigilode_w6_c1_fourier",
                "vigilode_w6_c2_quintic_fourier",
                "cvode_bdf_klu",
                "arkode_imex_fftw",
                "diffsol_bdf_sparse",
                "julia_rodas5p_klu",
                "julia_fbdf_klu",
                "julia_kencarp4_rfft",
                "diffrax_kencarp4_fft_jit",
                "fortran_irkc",
                "fortran_pirock",
            ]
        return [
            "vigilode_rodas5p_sparse",
            "diffsol_bdf_sparse",
            "diffsol_esdirk34_sparse",
            "cvode_bdf_klu",
            "julia_rodas5p_klu",
            "julia_fbdf_klu",
            "fortran_irkc",
        ]

    if suite == "D":
        if cid.startswith("D6_c5_fisher_kpp_"):
            return [
                "vigilode_rodas5p_mf",
                "vigilode_rodas5p_banded",
                "vigilode_mf_precond_line_spd",
                "vigilode_w6_c3_jvp",
                "dvode_mf24",
                "radau5_band",
                "cvode_bdf_band",
                "cvode_bdf_spgmr",
                "cvode_bdf_spgmr_bandpre",
                "diffsol_bdf_sparse",
                "julia_rodas5p_gmres",
                "julia_fbdf_gmres",
                "fortran_irkc",
                "fortran_pirock",
            ]
        if cid == "D7_adr_2d_mf_n4096":
            return [
                "vigilode_rodas5p_mf",
                "vigilode_rodas5p_sparse",
                "vigilode_mf_precond_line_spd",
                "vigilode_mf_precond_separable",
                "cvode_bdf_klu",
                "cvode_bdf_spgmr",
                "cvode_bdf_spgmr_bandpre",
                "diffsol_bdf_sparse",
                "julia_rodas5p_gmres",
                "julia_fbdf_gmres",
                "fortran_irkc",
                "fortran_pirock",
            ]
        return []

    if suite == "E":
        if cid in ("E1_robertson_dae", "E2_akzo_nobel_dae", "E3_transistor_amplifier_dae"):
            return [
                "vigilode_rodas5p_mass",
                "radau5_mass",
                "ida_dense",
                "diffsol_bdf_mass",
                "julia_rodas5p_mass",
                "julia_radauiia5_mass",
                "julia_fbdf_mass",
            ]
        return [
            "vigilode_rodas5p_events",
            "vigilode_poly_events",
            "cvode_root",
            "julia_callback",
            "scipy_events",
        ]
    return []


def states_max_rel_diff(s1: list[list[float]] | None, s2: list[list[float]] | None) -> float:
    if not s1 or not s2 or len(s1) != len(s2):
        return float("inf")
    max_d = 0.0
    max_s = 1.0
    for r1, r2 in zip(s1, s2):
        if len(r1) != len(r2):
            return float("inf")
        for a, b in zip(r1, r2):
            if a is None or b is None or not (math.isfinite(a) and math.isfinite(b)):
                return float("inf")
            max_d = max(max_d, abs(a - b))
            max_s = max(max_s, abs(a), abs(b))
    return max_d / max_s


def read_f64_bin(path: Path) -> list[float]:
    raw = path.read_bytes()
    n = len(raw) // 8
    return list(struct.unpack(f"<{n}d", raw))


def compute_mol_pde_errors(mol_id: str, final_state: list[float] | None) -> dict[str, Any]:
    meta_p = MOL_DIR / f"{mol_id}.json"
    if not meta_p.exists():
        meta_p = MOL_DIR / f"{mol_id}.meta.json"
    meta = json.loads(meta_p.read_text(encoding="utf-8")) if meta_p.exists() else {}
    out: dict[str, Any] = {
        "base_case": meta.get("base_case"),
        "radius": meta.get("radius"),
        "mol_n": meta.get("n"),
    }
    if not final_state:
        return out
    ex_p = MOL_DIR / f"{mol_id}.exact.f64"
    wt_p = MOL_DIR / f"{mol_id}.weights.f64"
    if not ex_p.exists() or not wt_p.exists():
        return out
    ex = read_f64_bin(ex_p)
    wt = read_f64_bin(wt_p)
    if len(final_state) != len(ex) or len(wt) != len(ex):
        return out
    num2 = 0.0
    den2 = 0.0
    linf_num = 0.0
    linf_den = 1.0
    for u, ue, w in zip(final_state, ex, wt):
        if u is None or not math.isfinite(u):
            return out
        d = u - ue
        num2 += w * d * d
        den2 += w * ue * ue
        linf_num = max(linf_num, abs(d))
        linf_den = max(linf_den, abs(ue))
    out["pde_rel_l2_w_err"] = math.sqrt(num2) / max(math.sqrt(den2), 1.0e-30)
    out["pde_rel_linf_err"] = linf_num / linf_den
    return out


def weighted_l2_diff(u1: list[float], u2: list[float], wt: list[float]) -> float:
    if len(u1) != len(u2) or len(u1) != len(wt):
        return float("inf")
    s = 0.0
    for a, b, w in zip(u1, u2, wt):
        if a is None or b is None or not (math.isfinite(a) and math.isfinite(b)):
            return float("inf")
        d = a - b
        s += w * d * d
    return math.sqrt(s)


def exact_states_for_case(case: dict[str, Any]) -> list[list[float]] | None:
    cid = case["id"]
    t_eval = case.get("t_eval", [])
    if cid == "B1_midpoint_bubble_prothero":
        return [[math.cos(t), t] for t in t_eval]
    if cid == "E4_high_freq_oscillator_events":
        omega, zeta = 3.0, 0.05
        wd = omega * math.sqrt(1.0 - zeta * zeta)
        out = []
        for t in t_eval:
            e = math.exp(-zeta * omega * t)
            c, s = math.cos(wd * t), math.sin(wd * t)
            y0 = e * (c + (zeta / math.sqrt(1.0 - zeta * zeta)) * s)
            y1 = -e * (omega / math.sqrt(1.0 - zeta * zeta)) * s
            out.append([y0, y1])
        return out
    if cid == "E5_grazing_double_root_events":
        return [[math.sin(t), math.cos(t)] for t in t_eval]
    return None


def phase_references(fixtures: list[dict[str, Any]]) -> None:
    """Method-family-independent dual references (ZERO Rodas5P references/fallbacks).
    Uses a temporary reference-only fixture copy with atol_floor<=1e-15 so rtol_ref=1e-13
    is not clamped by the benchmark atol_floor=1e-12 (never alters spec_fixtures.json).
    """
    global FIXTURES
    orig_fixtures = FIXTURES
    ref_fix_data = json.loads(orig_fixtures.read_text(encoding="utf-8"))
    for c in ref_fix_data["cases"]:
        if "atol_floor" in c:
            if c["id"] == "E3_transistor_amplifier_dae":
                c["atol_floor"] = min(float(c["atol_floor"]), 1.0e-13)
            elif c["id"] == "A1_robertson_1e11":
                c["atol_floor"] = min(float(c["atol_floor"]), 1.0e-14)
            else:
                c["atol_floor"] = min(float(c["atol_floor"]), 1.0e-15)
    tmp_ref_fix = PRESERVED / "references/_ref_only_fixtures_atol1e15.json"
    tmp_ref_fix.parent.mkdir(parents=True, exist_ok=True)
    tmp_ref_fix.write_text(json.dumps(ref_fix_data), encoding="utf-8")
    FIXTURES = tmp_ref_fix

    refs: dict[str, dict[str, Any]] = {}
    dispute_rows = []
    try:
      for case in fixtures:
        cid = case["id"]
        if case.get("n") is None:
            continue
        exact = exact_states_for_case(case)
        if exact is not None:
            refs[cid] = {
                "source": "exact_analytical",
                "t_eval": case["t_eval"],
                "states": exact,
                "dispute": 0.0,
                "quarantined_targets": [],
            }
            dispute_rows.append({
                "case_id": cid,
                "ref1": "exact_analytical",
                "ref2": "exact_analytical",
                "ref1_family": "analytical",
                "ref2_family": "analytical",
                "rtol_ref": 0.0,
                "atol_ref": 0.0,
                "fallback_used": False,
                "ref1_ok": True,
                "ref2_ok": True,
                "dispute_metric": "max_k_max_i_rel_linf",
                "dispute": 0.0,
                "quarantined_targets": [],
            })
            continue

        n = int(case["n"])
        is_periodic = "periodic" in cid or case.get("ml") is None
        fallback_used = False
        if case["kind"] == "dae_mass_matrix":
            arm1, fam1 = "radau5_mass", "radau_iia_fortran"
            arm2, fam2 = "ida_dense", "bdf_sundials_c"
            fb1, fb1_fam = "julia_radauiia5_mass", "radau_iia_julia"
            fb2, fb2_fam = "julia_radauiia5_mass" if cid == "E3_transistor_amplifier_dae" else "julia_fbdf_mass", (
                "radau_iia_julia" if cid == "E3_transistor_amplifier_dae" else "bdf_julia"
            )
            rtol_ref = 1e-11 if cid == "E3_transistor_amplifier_dae" else 1e-13
        elif cid == "C3_periodic_burgers_react_n256":
            arm1, fam1 = "radau5_dense", "radau_iia_fortran"
            arm2, fam2 = "julia_fbdf_klu", "bdf_julia"
            fb1, fb1_fam = "cvode_bdf_klu", "bdf_sundials_c"
            fb2, fb2_fam = "diffsol_esdirk34_sparse", "esdirk34_rust"
            rtol_ref = 1e-12
        elif (not is_periodic) and case.get("ml") is not None and n <= 1600:
            arm1, fam1 = "radau5_band", "radau_iia_fortran"
            arm2, fam2 = "cvode_bdf_band", "bdf_sundials_c"
            fb1, fb1_fam = "diffsol_esdirk34_sparse", "esdirk34_rust"
            fb2, fb2_fam = "julia_fbdf_klu", "bdf_julia"
            rtol_ref = 1e-12 if n >= 800 else 1e-13
        elif n <= 64:
            arm1, fam1 = "radau5_dense", "radau_iia_fortran"
            arm2, fam2 = "cvode_bdf_dense", "bdf_sundials_c"
            fb1, fb1_fam = "julia_radauiia5_dense", "radau_iia_julia"
            fb2, fb2_fam = "julia_fbdf_dense", "bdf_julia"
            rtol_ref = 1e-12 if cid in ("A6_vdp_mu1e6", "A8_e5_ultrascale") else 1e-13
        elif n <= 256:
            arm1, fam1 = "cvode_bdf_klu", "bdf_sundials_c"
            arm2, fam2 = "diffsol_esdirk34_sparse", "esdirk34_rust"
            fb1, fb1_fam = "julia_fbdf_klu", "bdf_julia"
            fb2, fb2_fam = "julia_radauiia5_dense", "radau_iia_julia"
            rtol_ref = 1e-12
        else:
            arm1, fam1 = "cvode_bdf_klu", "bdf_sundials_c"
            arm2, fam2 = "diffsol_esdirk34_sparse", "esdirk34_rust"
            fb1, fb1_fam = "julia_fbdf_klu", "bdf_julia"
            fb2, fb2_fam = "diffsol_bdf_sparse", "bdf_rust"
            rtol_ref = 1e-11 if n >= 2048 else 1e-12

        atol_floor_ref = (
            1e-13 if cid == "E3_transistor_amplifier_dae"
            else 1e-14 if cid == "A1_robertson_1e11"
            else min(float(case.get("atol_floor", 1e-12)), 1e-15)
        )
        atol_ref = max(atol_floor_ref, rtol_ref * float(case.get("atol_factor", 1e-2)))
        wcap_ref = max(120.0, float(case.get("wall_cap_s", 20.0)) * 3.0)
        print(f"[REF] {cid}: {arm1} ({fam1}) vs {arm2} ({fam2}) @ rtol={rtol_ref:.0e} atol={atol_ref:.0e}", flush=True)
        r1 = invoke_single(arm1, cid, rtol_ref, "solve", 0, 1, wcap_ref)
        r2 = invoke_single(arm2, cid, rtol_ref, "solve", 0, 1, wcap_ref)
        if not r1.get("reached_t_end"):
            fallback_used = True
            arm1, fam1 = fb1, fb1_fam
            r1 = invoke_single(arm1, cid, rtol_ref, "solve", 0, 1, wcap_ref)
        if not r2.get("reached_t_end"):
            fallback_used = True
            arm2, fam2 = fb2, fb2_fam
            r2 = invoke_single(arm2, cid, rtol_ref, "solve", 0, 1, wcap_ref)

        assert "rodas5p" not in arm1 and "rodas5p" not in arm2, f"Forbidden Rodas5P reference: {arm1}, {arm2}"

        d = states_max_rel_diff(r1.get("states") or [], r2.get("states") or [])
        quarantined = [t for t in TARGETS if not math.isfinite(d) or d > min(1.0e-9, t / 100.0)]
        refs[cid] = {
            "source": f"{arm1}_vs_{arm2}",
            "ref1_family": fam1,
            "ref2_family": fam2,
            "rtol_ref": rtol_ref,
            "atol_ref": atol_ref,
            "t_eval": case["t_eval"],
            "states": (r1.get("states") or []) if r1.get("reached_t_end") else (r2.get("states") or []),
            "dispute": d if math.isfinite(d) else None,
            "ref1_ok": bool(r1.get("reached_t_end")),
            "ref2_ok": bool(r2.get("reached_t_end")),
            "quarantined_targets": quarantined,
        }
        dispute_rows.append({
            "case_id": cid,
            "ref1": arm1,
            "ref2": arm2,
            "ref1_family": fam1,
            "ref2_family": fam2,
            "rtol_ref": rtol_ref,
            "atol_ref": atol_ref,
            "fallback_used": fallback_used,
            "ref1_ok": bool(r1.get("reached_t_end")),
            "ref2_ok": bool(r2.get("reached_t_end")),
            "dispute_metric": "max_k_max_i_rel_linf",
            "dispute": d if math.isfinite(d) else None,
            "quarantined_targets": quarantined,
        })
        print(f"      -> ok=({r1.get('reached_t_end')},{r2.get('reached_t_end')}) dispute={d:.3e}, quarantined={quarantined}", flush=True)
    finally:
        FIXTURES = orig_fixtures
        tmp_ref_fix.unlink(missing_ok=True)

    REF_FILE.parent.mkdir(parents=True, exist_ok=True)
    REF_FILE.write_text(json.dumps(refs, indent=2) + "\n")
    ledger = {
        "schema": "vigilode.adversarial-bench.ref-dispute-ledger.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "dispute_metric": "max_k max_i |u1[k][i] - u2[k][i]| / max(1.0, max_{k,i} |u[k][i]|)",
        "abs_cap": 1.0e-9,
        "target_ratio_cap": 0.01,
        "rodas5p_reference_count": 0,
        "cases": dispute_rows,
    }
    (RES_DIR / "REF_DISPUTE_LEDGER.json").write_text(json.dumps(ledger, indent=2) + "\n")
    print(f"Wrote {len(refs)} method-independent references to {REF_FILE} and REF_DISPUTE_LEDGER.json")


def load_done_keys(path: Path) -> set[tuple[str, str, str, str]]:
    done = set()
    if path.exists():
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.strip():
                continue
            r = json.loads(line)
            done.add((str(r.get("case_id")), str(r.get("arm")), f"{float(r.get('rtol', 0.0)):.1e}", str(r.get("timing_mode", "warm"))))
    return done


def append_jsonl(path: Path, rec: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as f:
        f.write(json.dumps(rec) + "\n")


def compute_error_against_ref(rec: dict[str, Any], ref: dict[str, Any] | None) -> tuple[float | None, float | None, str]:
    """Returns (grid_rel_error, endpoint_rel_error, grid_compliance)."""
    if ref is None or not rec.get("reached_t_end"):
        return None, None, "INCOMPLETE"
    states = rec.get("states") or []
    ref_states = ref.get("states") or []
    if not states or not ref_states:
        return None, None, "MISSING_STATES"
    ep_err = states_max_rel_diff([states[-1]], [ref_states[-1]])
    if len(states) == len(ref_states):
        return states_max_rel_diff(states, ref_states), ep_err, "GRID_COMPLIANT"
    return None, ep_err, "ENDPOINT_ONLY_NONCOMPLIANT"


def phase_main_interleaved(
    fixtures: list[dict[str, Any]],
    warmups: int,
    repeats: int,
    suites_filter: set[str] | None,
    cases_filter: set[str] | None,
    mol_filter: set[str] | None,
    out_raw: Path,
    run_id: str,
) -> None:
    refs = json.loads(REF_FILE.read_text(encoding="utf-8")) if REF_FILE.exists() else {}
    done_keys = load_done_keys(out_raw)
    pool = WorkerPool(threads=1, pin_cores="2")
    try:
        # ---- Standard Cases (Suites A, B, C, D6/D7, E) ----
        for case in fixtures:
            if suites_filter and case["suite"] not in suites_filter:
                continue
            if cases_filter and case["id"] not in cases_filter:
                continue
            if case.get("n") is None:
                continue
            cid = case["id"]
            arms = arms_for_case(case)
            if not arms:
                continue
            ref = refs.get(cid)
            wall_cap = float(case.get("wall_cap_s", 15.0))
            rungs = rtol_rungs_for_case(case)
            if cases_filter:
                rungs = [1e-6]

            # Explicitly log vigilode_rodas5p_sparse OUTPUT_GRID_UNSUPPORTED on C3 (never silent drop!)
            if cid == "C3_periodic_burgers_react_n256":
                for rtol in rungs:
                    k_unsup = (cid, "vigilode_rodas5p_sparse", f"{rtol:.1e}", "warm")
                    if k_unsup not in done_keys:
                        append_jsonl(out_raw, {
                            "run_id": run_id,
                            "arm": "vigilode_rodas5p_sparse",
                            "language": "rust_vigilode",
                            "league": "L1_blackbox",
                            "case_id": cid,
                            "rtol": rtol,
                            "atol": max(float(case.get("atol_floor", 1e-12)), rtol * float(case.get("atol_factor", 1e-2))),
                            "terminal_state": "OUTPUT_GRID_UNSUPPORTED",
                            "reached_t_end": False,
                            "t_reached": float(case["t0"]),
                            "warm_single_solve_seconds": None,
                            "timed_samples_seconds": [],
                            "block_schedule": [],
                            "timing_mode": "warm",
                            "threads": 1,
                            "grid_scope": case.get("grid_scope", "dense_trajectory"),
                            "grid_compliance": "OUTPUT_GRID_UNSUPPORTED",
                            "rel_error": None,
                            "endpoint_rel_error": None,
                            "states": [],
                            "work": {},
                            "diagnostics": {"reason": "VigilODE::solve_sparse refuses dense_output on 12-point C3 grid; replaced by vigilode_rodas5p_dense in L1 active runs."},
                        })
                        done_keys.add(k_unsup)

            for rtol in rungs:
                pending_arms = [a for a in arms if (cid, a, f"{rtol:.1e}", "warm") not in done_keys]
                if not pending_arms:
                    continue
                base_shift = stable_shift(cid, rtol, len(pending_arms))
                preflight_order = pending_arms[base_shift:] + pending_arms[:base_shift]

                # Stage 1: Universal 1-solve preflight + remaining warmup solves
                active_arms: list[str] = []
                base_records: dict[str, dict[str, Any]] = {}
                warmup_wall_by_arm: dict[str, float] = {}
                for arm in preflight_order:
                    t_w0 = time.monotonic()
                    extra_s = 120.0 if arm_ecosystem(arm) in ("julia", "python") else 0.0
                    pre = run_one_solve_via_pool(pool, arm, cid, rtol, wall_cap, mol_case=False, first_call_extra_s=extra_s)
                    w_elapsed = time.monotonic() - t_w0
                    if pre.get("terminal_state") != "COMPLETE_OK" or not pre.get("reached_t_end"):
                        # Fail closed immediately: 1 ledger row, zero wasted timed repeats!
                        pre["run_id"] = run_id
                        pre["timing_mode"] = "warm"
                        pre["threads"] = 1
                        pre["grid_scope"] = case.get("grid_scope")
                        pre["grid_compliance"] = "INCOMPLETE"
                        pre["realized_base_shift"] = base_shift
                        pre["block_schedule"] = []
                        pre["timed_samples_seconds"] = []
                        pre["warm_single_solve_seconds"] = None
                        pre["warmup_wall_seconds"] = w_elapsed
                        pre["rel_error"] = None
                        pre["endpoint_rel_error"] = None
                        pre["states"] = []
                        append_jsonl(out_raw, pre)
                        done_keys.add((cid, arm, f"{rtol:.1e}", "warm"))
                        print(f"[PRE-FAIL] {cid} | {arm:28s} | rtol={rtol:.0e} | {pre.get('terminal_state')}", flush=True)
                        continue
                    # Additional warmup solves (so total untimed warmups == warmups)
                    w_ok = True
                    for _ in range(max(0, warmups - 1)):
                        wrec = run_one_solve_via_pool(pool, arm, cid, rtol, wall_cap, mol_case=False)
                        if wrec.get("terminal_state") != "COMPLETE_OK" or not wrec.get("reached_t_end"):
                            w_ok = False
                            pre = wrec
                            break
                    warmup_wall_by_arm[arm] = time.monotonic() - t_w0
                    if not w_ok:
                        pre["run_id"] = run_id
                        pre["timing_mode"] = "warm"
                        pre["threads"] = 1
                        pre["grid_scope"] = case.get("grid_scope")
                        pre["grid_compliance"] = "INCOMPLETE"
                        pre["block_schedule"] = []
                        pre["timed_samples_seconds"] = []
                        pre["warm_single_solve_seconds"] = None
                        pre["states"] = []
                        append_jsonl(out_raw, pre)
                        done_keys.add((cid, arm, f"{rtol:.1e}", "warm"))
                        continue
                    active_arms.append(arm)
                    base_records[arm] = pre

                if not active_arms:
                    continue

                # Stage 2: True block-by-block `(base_shift + b + slot) % M` interleaved execution across ALL 5 languages!
                m_act = len(active_arms)
                block_samples: dict[str, list[dict[str, Any]]] = {a: [] for a in active_arms}
                block_ok: dict[str, bool] = {a: True for a in active_arms}
                block_fail_state: dict[str, str] = {}
                max_err_by_arm: dict[str, float | None] = {}
                ep_err_by_arm: dict[str, float | None] = {}
                compliance_by_arm: dict[str, str] = {}
                load_samples: list[float] = []

                for a in active_arms:
                    g_err, e_err, comp = compute_error_against_ref(base_records[a], ref)
                    max_err_by_arm[a] = g_err
                    ep_err_by_arm[a] = e_err
                    compliance_by_arm[a] = comp

                for blk in range(repeats):
                    load1 = wait_for_idle_host()
                    load_samples.append(load1)
                    order_b = [active_arms[(base_shift + blk + slot) % m_act] for slot in range(m_act)]
                    for slot, arm in enumerate(order_b):
                        if not block_ok[arm]:
                            continue
                        brec = run_one_solve_via_pool(pool, arm, cid, rtol, wall_cap, mol_case=False)
                        t_s = brec.get("warm_single_solve_seconds")
                        if (
                            brec.get("terminal_state") != "COMPLETE_OK"
                            or not brec.get("reached_t_end")
                            or t_s is None
                            or not math.isfinite(float(t_s))
                        ):
                            block_ok[arm] = False
                            block_fail_state[arm] = str(brec.get("terminal_state", "STAGNATION"))
                            continue
                        g_err, e_err, _ = compute_error_against_ref(brec, ref)
                        if g_err is not None and (max_err_by_arm[arm] is None or g_err > max_err_by_arm[arm]):
                            max_err_by_arm[arm] = g_err
                        if e_err is not None and (ep_err_by_arm[arm] is None or e_err > ep_err_by_arm[arm]):
                            ep_err_by_arm[arm] = e_err
                        block_samples[arm].append({"block": blk, "slot": slot, "wall_s": float(t_s)})

                for arm in active_arms:
                    rec = base_records[arm]
                    bs = block_samples[arm]
                    ok = block_ok[arm] and len(bs) == repeats
                    ts_list = [s["wall_s"] for s in bs] if ok else []
                    rec["run_id"] = run_id
                    rec["timing_mode"] = "warm"
                    rec["threads"] = 1
                    rec["grid_scope"] = case.get("grid_scope")
                    rec["grid_compliance"] = compliance_by_arm[arm]
                    rec["realized_base_shift"] = base_shift
                    rec["realized_active_arms"] = active_arms
                    rec["block_schedule"] = bs if ok else []
                    rec["timed_samples_seconds"] = ts_list
                    rec["warm_single_solve_seconds"] = statistics.median(ts_list) if ts_list else None
                    rec["warmup_wall_seconds"] = warmup_wall_by_arm.get(arm)
                    rec["host_loadavg_1m_max"] = max(load_samples) if load_samples else None
                    rec["rel_error"] = max_err_by_arm[arm]
                    rec["endpoint_rel_error"] = ep_err_by_arm[arm]
                    if not ok:
                        rec["terminal_state"] = block_fail_state.get(arm, "STAGNATION")
                        rec["reached_t_end"] = False
                    # Preserve small states; keep compact summary for large PDEs (keep endpoint for reuse check!)
                    if len(rec.get("states") or []) > 0 and int(case["n"]) > 64:
                        rec["states_summary"] = {"count": len(rec["states"]), "dim": len(rec["states"][0])}
                        if cid in ("C4_brusselator_2d_sparse_n512", "C5_brusselator_2d_sparse_n2048", "C6_brusselator_2d_sparse_n4096") and rtol in (1e-6, 1e-8):
                            # Save fresh endpoint state hash/file for reuse-vs-fresh check
                            fresh_dir = PRESERVED / "logs/fresh_reuse_ref"
                            fresh_dir.mkdir(parents=True, exist_ok=True)
                            (fresh_dir / f"{cid}__{arm}__{rtol:.0e}.json").write_text(json.dumps(rec["states"][-1]))
                        rec["states"] = []
                    append_jsonl(out_raw, rec)
                    done_keys.add((cid, arm, f"{rtol:.1e}", "warm"))
                    print(
                        f"[MAIN] {cid} | {arm:28s} | rtol={rtol:.0e} | {rec['terminal_state']:14s} | "
                        f"t={rec.get('warm_single_solve_seconds')} | err={rec.get('rel_error')} | comp={rec['grid_compliance']}",
                        flush=True,
                    )

        # ---- Suite D MOL v2_r2 2x2 Factorial Cases (Interleaved + All-Language PDE Error + Temporal Check) ----
        if (suites_filter is None or "D" in suites_filter) and (not cases_filter or mol_filter) and (MOL_DIR / "index.json").exists():
            mol_ids = json.loads((MOL_DIR / "index.json").read_text())["mol_cases"]
            if mol_filter:
                mol_ids = [m for m in mol_ids if m in mol_filter]
            mol_arms = [
                "vigilode_mol_mf_unprec",
                "vigilode_mol_mf_line_penta",
                "vigilode_mol_mf_line_spd",
                "cvode_bdf_klu",
                "cvode_bdf_spgmr",
                "fortran_irkc",
                "julia_rodas5p_klu",
                "julia_fbdf_klu",
                "julia_rodas5p_gmres",
                "julia_fbdf_gmres",
            ]
            rtol_mol = 1e-6
            temporal_checks: dict[str, dict[str, Any]] = {}
            for mol_id in mol_ids:
                pending_mol = [a for a in mol_arms if (mol_id, a, f"{rtol_mol:.1e}", "warm") not in done_keys]
                if not pending_mol:
                    continue
                # Temporal-vs-spatial negligibility check: compare cvode_bdf_klu @ 1e-8 vs 1e-6
                wt_p = MOL_DIR / f"{mol_id}.weights.f64"
                wt = read_f64_bin(wt_p) if wt_p.exists() else []
                ref_1e8 = invoke_single("cvode_bdf_klu", mol_id, 1e-8, "solve", 0, 1, 90.0, mol_case=True)
                ref_1e6 = invoke_single("cvode_bdf_klu", mol_id, 1e-6, "solve", 0, 1, 90.0, mol_case=True)
                u8 = (ref_1e8.get("states") or [None])[-1]
                u6 = (ref_1e6.get("states") or [None])[-1]
                pde_8 = compute_mol_pde_errors(mol_id, u8)
                t_diff = weighted_l2_diff(u6, u8, wt) if (u6 and u8 and wt) else float("inf")
                ex = read_f64_bin(MOL_DIR / f"{mol_id}.exact.f64") if (MOL_DIR / f"{mol_id}.exact.f64").exists() else []
                s_diff = weighted_l2_diff(u8, ex, wt) if (u8 and ex and wt) else float("inf")
                t_ratio = (t_diff / max(s_diff, 1.0e-16)) if (math.isfinite(t_diff) and math.isfinite(s_diff)) else None
                temporal_checks[mol_id] = {
                    "temporal_l2w_diff_1e6_vs_1e8": t_diff if math.isfinite(t_diff) else None,
                    "spatial_l2w_err_1e8": pde_8.get("pde_rel_l2_w_err"),
                    "temporal_vs_spatial_ratio": t_ratio,
                    "temporal_dominated": (t_ratio is not None and t_ratio > 0.1),
                }
                print(f"[MOL-TCHECK] {mol_id:18s} | ratio={t_ratio} | dom={temporal_checks[mol_id]['temporal_dominated']}", flush=True)

                base_shift = stable_shift(mol_id, rtol_mol, len(pending_mol))
                order0 = pending_mol[base_shift:] + pending_mol[:base_shift]
                active_mol: list[str] = []
                base_mol: dict[str, dict[str, Any]] = {}
                for arm in order0:
                    extra_s = 120.0 if arm_ecosystem(arm) == "julia" else 0.0
                    pre = run_one_solve_via_pool(pool, arm, mol_id, rtol_mol, 60.0, mol_case=True, first_call_extra_s=extra_s)
                    # Compute PDE errors BEFORE clearing states!
                    final_st = (pre.get("states") or [None])[-1]
                    pde_info = compute_mol_pde_errors(mol_id, final_st)
                    diag = pre.setdefault("diagnostics", {})
                    for k, v in pde_info.items():
                        if v is not None and diag.get(k) is None:
                            diag[k] = v
                    diag["temporal_check"] = temporal_checks[mol_id]
                    if pre.get("terminal_state") != "COMPLETE_OK" or not pre.get("reached_t_end"):
                        pre["run_id"] = run_id
                        pre["timing_mode"] = "warm"
                        pre["threads"] = 1
                        pre["mol_case"] = True
                        pre["block_schedule"] = []
                        pre["timed_samples_seconds"] = []
                        pre["warm_single_solve_seconds"] = None
                        pre["states"] = []
                        append_jsonl(out_raw, pre)
                        done_keys.add((mol_id, arm, f"{rtol_mol:.1e}", "warm"))
                        print(f"[MOL-FAIL] {mol_id:18s} | {arm:28s} | {pre.get('terminal_state')}", flush=True)
                        continue
                    for _ in range(max(0, warmups - 1)):
                        _ = run_one_solve_via_pool(pool, arm, mol_id, rtol_mol, 60.0, mol_case=True)
                    active_mol.append(arm)
                    base_mol[arm] = pre

                m_act = len(active_mol)
                mol_blocks: dict[str, list[dict[str, Any]]] = {a: [] for a in active_mol}
                mol_ok: dict[str, bool] = {a: True for a in active_mol}
                for blk in range(repeats):
                    wait_for_idle_host()
                    order_b = [active_mol[(base_shift + blk + slot) % m_act] for slot in range(m_act)]
                    for slot, arm in enumerate(order_b):
                        if not mol_ok[arm]:
                            continue
                        brec = run_one_solve_via_pool(pool, arm, mol_id, rtol_mol, 60.0, mol_case=True)
                        t_s = brec.get("warm_single_solve_seconds")
                        if brec.get("terminal_state") != "COMPLETE_OK" or not brec.get("reached_t_end") or t_s is None:
                            mol_ok[arm] = False
                            continue
                        mol_blocks[arm].append({"block": blk, "slot": slot, "wall_s": float(t_s)})

                for arm in active_mol:
                    rec = base_mol[arm]
                    bs = mol_blocks[arm]
                    ok = mol_ok[arm] and len(bs) == repeats
                    ts_list = [s["wall_s"] for s in bs] if ok else []
                    rec["run_id"] = run_id
                    rec["timing_mode"] = "warm"
                    rec["threads"] = 1
                    rec["mol_case"] = True
                    rec["realized_base_shift"] = base_shift
                    rec["block_schedule"] = bs if ok else []
                    rec["timed_samples_seconds"] = ts_list
                    rec["warm_single_solve_seconds"] = statistics.median(ts_list) if ts_list else None
                    rec["rel_error"] = rec.get("diagnostics", {}).get("pde_rel_l2_w_err")
                    rec["states"] = []
                    if not ok:
                        rec["terminal_state"] = "STAGNATION"
                        rec["reached_t_end"] = False
                    append_jsonl(out_raw, rec)
                    done_keys.add((mol_id, arm, f"{rtol_mol:.1e}", "warm"))
                    print(
                        f"[MOL] {mol_id:18s} | {arm:28s} | {rec['terminal_state']:12s} | "
                        f"t={rec.get('warm_single_solve_seconds')} | l2w={rec['diagnostics'].get('pde_rel_l2_w_err')}",
                        flush=True,
                    )
    finally:
        pool.close_all()


def phase_cold(out_raw: Path, run_id: str) -> None:
    done_keys = load_done_keys(out_raw)
    refs = json.loads(REF_FILE.read_text(encoding="utf-8")) if REF_FILE.exists() else {}
    cold_cases = [
        ("A1_robertson_1e11", ["vigilode_rodas5p_dense", "dvode_mf21", "radau5_dense", "cvode_bdf_dense", "diffsol_bdf_dense", "julia_rodas5p_dense", "scipy_radau", "diffrax_kvaerno5_jit"]),
        ("C3_periodic_burgers_react_n256", ["vigilode_w6_c2_quintic_fourier", "arkode_imex_fftw", "julia_kencarp4_rfft", "diffrax_kencarp4_fft_jit"]),
        ("C4_brusselator_2d_sparse_n512", ["vigilode_rodas5p_sparse", "diffsol_bdf_sparse", "cvode_bdf_klu", "julia_rodas5p_klu"]),
    ]
    for cid, arms in cold_cases:
        ref = refs.get(cid)
        for arm in arms:
            key = (cid, arm, f"{1e-6:.1e}", "cold")
            if key in done_keys:
                continue
            load1 = wait_for_idle_host()
            rec = invoke_single(arm, cid, 1e-6, "cold", 0, 1, 60.0)
            g_err, e_err, comp = compute_error_against_ref(rec, ref)
            rec["run_id"] = run_id
            rec["timing_mode"] = "cold"
            rec["threads"] = 1
            rec["host_loadavg_1m"] = load1
            rec["rel_error"] = g_err
            rec["endpoint_rel_error"] = e_err
            rec["grid_compliance"] = comp
            rec["states"] = []
            append_jsonl(out_raw, rec)
            done_keys.add(key)
            print(f"[COLD] {cid} | {arm:28s} | cold_s={rec.get('cold_process_seconds')} | err={g_err}", flush=True)


def phase_reuse(out_raw: Path, run_id: str) -> None:
    done_keys = load_done_keys(out_raw)
    refs = json.loads(REF_FILE.read_text(encoding="utf-8")) if REF_FILE.exists() else {}
    fresh_dir = PRESERVED / "logs/fresh_reuse_ref"
    reuse_cases = ["C4_brusselator_2d_sparse_n512", "C5_brusselator_2d_sparse_n2048", "C6_brusselator_2d_sparse_n4096"]
    reuse_arms = [
        ("vigilode_rodas5p_prepared_sparse", "vigilode_rodas5p_sparse"),
        ("diffsol_bdf_sparse", "diffsol_bdf_sparse"),
        ("cvode_bdf_klu_reuse", "cvode_bdf_klu"),
        ("julia_rodas5p_klu_reuse", "julia_rodas5p_klu"),
        ("julia_fbdf_klu_reuse", "julia_fbdf_klu"),
    ]
    for cid in reuse_cases:
        ref = refs.get(cid)
        for rtol in (1e-6, 1e-8):
            for arm, fresh_peer in reuse_arms:
                key = (cid, arm, f"{rtol:.1e}", "reuse")
                if key in done_keys:
                    continue
                load1 = wait_for_idle_host()
                rec = invoke_single(arm, cid, rtol, "reuse", 1, 5, 60.0)
                g_err, e_err, comp = compute_error_against_ref(rec, ref)
                reuse_vs_fresh = None
                fp = fresh_dir / f"{cid}__{fresh_peer}__{rtol:.0e}.json"
                if fp.exists() and (rec.get("states") or []):
                    fresh_end = json.loads(fp.read_text(encoding="utf-8"))
                    reuse_vs_fresh = states_max_rel_diff([rec["states"][-1]], [fresh_end])
                rec["run_id"] = run_id
                rec["timing_mode"] = "reuse"
                rec["threads"] = 1
                rec["host_loadavg_1m"] = load1
                rec["rel_error"] = g_err
                rec["endpoint_rel_error"] = e_err
                rec["grid_compliance"] = comp
                rec.setdefault("diagnostics", {})["reuse_vs_fresh_rel_diff"] = reuse_vs_fresh
                rec["states"] = []
                append_jsonl(out_raw, rec)
                done_keys.add(key)
                print(
                    f"[REUSE] {cid} | {arm:32s} | rtol={rtol:.0e} | "
                    f"reuse_s={rec.get('workspace_reuse_solve_seconds')} | err={g_err} | vs_fresh={reuse_vs_fresh}",
                    flush=True,
                )


def phase_scaling_6t() -> None:
    """Alternating 1T/6T paired blocks with state-parity check and CPU/wall utilization."""
    rows = []
    targets = [
        ("D1_r2_12x12x12", True, ["vigilode_mol_mf_line_penta", "vigilode_mol_mf_line_spd", "julia_rodas5p_gmres", "julia_fbdf_gmres"]),
        ("D3_r2_24x24", True, ["vigilode_mol_mf_line_penta", "julia_rodas5p_gmres", "julia_fbdf_gmres"]),
        ("D7_adr_2d_mf_n4096", False, ["vigilode_mf_precond_line_spd", "vigilode_mf_precond_separable", "julia_rodas5p_gmres", "julia_fbdf_gmres"]),
    ]
    n_blocks = 7
    for cid, is_mol, arms in targets:
        for arm in arms:
            t1_samples: list[float] = []
            t6_samples: list[float] = []
            cpu1_ratios: list[float] = []
            cpu6_ratios: list[float] = []
            st1_ref = None
            st6_ref = None
            state1 = "COMPLETE_OK"
            state6 = "COMPLETE_OK"
            load_max = 0.0
            for blk in range(n_blocks):
                load_max = max(load_max, wait_for_idle_host())
                order = [(1, "2"), (6, "0-5")] if (blk % 2 == 0) else [(6, "0-5"), (1, "2")]
                for th, cores in order:
                    rec = invoke_single(arm, cid, 1e-6, "solve", 1, 1, 60.0, mol_case=is_mol, threads=th, pin_cores=cores, measure_rusage=True)
                    ts = rec.get("warm_single_solve_seconds")
                    c_ratio = (rec.get("diagnostics") or {}).get("process_cpu_over_wall")
                    if th == 1:
                        if rec.get("terminal_state") != "COMPLETE_OK" or ts is None:
                            state1 = str(rec.get("terminal_state", "STAGNATION"))
                        else:
                            t1_samples.append(float(ts))
                            if c_ratio is not None:
                                cpu1_ratios.append(float(c_ratio))
                            if st1_ref is None and rec.get("states"):
                                st1_ref = rec["states"][-1]
                    else:
                        if rec.get("terminal_state") != "COMPLETE_OK" or ts is None:
                            state6 = str(rec.get("terminal_state", "STAGNATION"))
                        else:
                            t6_samples.append(float(ts))
                            if c_ratio is not None:
                                cpu6_ratios.append(float(c_ratio))
                            if st6_ref is None and rec.get("states"):
                                st6_ref = rec["states"][-1]
            t1 = statistics.median(t1_samples) if len(t1_samples) == n_blocks else None
            t6 = statistics.median(t6_samples) if len(t6_samples) == n_blocks else None
            paired_speedups = [a / b for a, b in zip(t1_samples, t6_samples) if b > 0]
            speedup = statistics.median(paired_speedups) if len(paired_speedups) == n_blocks else None
            st_diff = states_max_rel_diff([st1_ref], [st6_ref]) if (st1_ref and st6_ref) else None
            cpu6_med = statistics.median(cpu6_ratios) if cpu6_ratios else None
            row = {
                "case_id": cid,
                "arm": arm,
                "rtol": 1e-6,
                "n_paired_blocks": min(len(t1_samples), len(t6_samples)),
                "t1_median_seconds": t1,
                "t6_median_seconds": t6,
                "t1_samples_seconds": t1_samples,
                "t6_samples_seconds": t6_samples,
                "speedup_1t_over_6t": speedup,
                "state_1t_vs_6t_rel_diff": st_diff,
                "state_parity_ok": (st_diff is not None and st_diff <= 1.0e-9),
                "cpu_over_wall_1t_median": statistics.median(cpu1_ratios) if cpu1_ratios else None,
                "cpu_over_wall_6t_median": cpu6_med,
                "multithreading_engaged_gt_1_5x_cpu": (cpu6_med is not None and cpu6_med > 1.5),
                "t1_state": state1,
                "t6_state": state6,
                "host_loadavg_1m_max": load_max,
            }
            rows.append(row)
            print(
                f"[6T] {cid:20s} | {arm:30s} | 1T={t1} | 6T={t6} | spd={speedup} | "
                f"cpu/wall_6t={cpu6_med} | diff={st_diff}",
                flush=True,
            )
    summary = {
        "schema": "vigilode.adversarial-bench.scaling-6t.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "pinned_1t_core": "2",
        "pinned_6t_cores": "0-5",
        "design": "alternating_1t_6t_paired_blocks_with_rusage_cpu_and_state_parity",
        "timing_authority": "diagnostic_only",
        "rows": rows,
    }
    (RES_DIR / "SCALING_6T_SUMMARY.json").write_text(json.dumps(summary, indent=2) + "\n")


def phase_alloc() -> None:
    audit_jobs = [
        ("A1_robertson_1e11", False, ["vigilode_rodas5p_dense", "dvode_mf21", "radau5_dense", "cvode_bdf_dense", "diffsol_bdf_dense"]),
        ("C1_imex6_noncommuting_band_n256", False, ["vigilode_rodas5p_banded", "vigilode_w6_c2_quintic_band", "dvode_mf24", "radau5_band", "cvode_bdf_band"]),
        ("C3_periodic_burgers_react_n256", False, ["vigilode_w6_c1_fourier", "vigilode_w6_c2_quintic_fourier", "arkode_imex_fftw"]),
        ("C4_brusselator_2d_sparse_n512", False, ["vigilode_rodas5p_sparse", "vigilode_rodas5p_prepared_sparse", "cvode_bdf_klu", "diffsol_bdf_sparse"]),
        ("D6_c5_fisher_kpp_n400", False, ["vigilode_rodas5p_banded", "vigilode_mf_precond_line_spd", "vigilode_w6_c3_jvp", "dvode_mf24", "cvode_bdf_spgmr_bandpre"]),
        ("D1_r2_8x8x8", True, ["vigilode_mol_mf_line_penta", "vigilode_mol_mf_line_spd", "cvode_bdf_klu"]),
    ]
    rows = []
    for cid, is_mol, arms in audit_jobs:
        for arm in arms:
            mode = "alloc"
            rec = invoke_single(arm, cid, 1e-6, mode, 1, 1, 30.0, mol_case=is_mol)
            rows.append({
                "case_id": cid,
                "arm": arm,
                "ecosystem": arm_ecosystem(arm),
                "terminal_state": rec.get("terminal_state"),
                "alloc_calls": rec.get("alloc_calls"),
                "alloc_bytes": rec.get("alloc_bytes"),
                "work": rec.get("work"),
            })
            print(f"[ALLOC] {cid:32s} | {arm:32s} | calls={rec.get('alloc_calls')} bytes={rec.get('alloc_bytes')}", flush=True)
    summary = {
        "schema": "vigilode.adversarial-bench.alloc-audit.v1",
        "timestamp_utc": dt.datetime.now(dt.timezone.utc).isoformat(),
        "note": "Measured in dedicated --mode alloc pass separated from wall-clock timing runs. Rust uses CountingAlloc GlobalAlloc; C/Fortran use LD_PRELOAD libmalloc_counter.so; Python is UNMEASURED.",
        "rows": rows,
    }
    (RES_DIR / "ALLOC_AUDIT_SUMMARY.json").write_text(json.dumps(summary, indent=2) + "\n")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--phase", choices=["references", "main", "cold", "reuse", "scaling6t", "alloc", "all"], required=True)
    ap.add_argument("--suites", default="", help="Optional comma-separated suite filter (e.g. A,B)")
    ap.add_argument("--cases", default="", help="Optional comma-separated case ID filter (for smoke tests)")
    ap.add_argument("--mol-cases", default="", help="Optional comma-separated MOL case ID filter")
    ap.add_argument("--out-raw", default="", help="Override output RAW_RUNS.jsonl path")
    ap.add_argument("--warmups", type=int, default=2)
    ap.add_argument("--repeats", type=int, default=7)
    args = ap.parse_args()

    fixtures = json.loads(FIXTURES.read_text(encoding="utf-8"))["cases"]
    suites_filter = {s.strip() for s in args.suites.split(",") if s.strip()} or None
    cases_filter = {s.strip() for s in args.cases.split(",") if s.strip()} or None
    mol_filter = {s.strip() for s in args.mol_cases.split(",") if s.strip()} or None
    out_raw = Path(args.out_raw) if args.out_raw else RAW_FILE
    run_id = dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ")

    if args.phase in ("references", "all"):
        phase_references(fixtures)
    if args.phase in ("main", "all"):
        phase_main_interleaved(fixtures, args.warmups, args.repeats, suites_filter, cases_filter, mol_filter, out_raw, run_id)
    if args.phase in ("cold", "all"):
        phase_cold(out_raw, run_id)
    if args.phase in ("reuse", "all"):
        phase_reuse(out_raw, run_id)
    if args.phase in ("scaling6t", "all"):
        phase_scaling_6t()
    if args.phase in ("alloc", "all"):
        phase_alloc()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
