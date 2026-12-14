"""Project-local native SakanaAI/AutoSim `0.1.2` execution adapter (`AS06`).

Strictly preserves the shared installation (`/home/cosmosapjw/.local/opt/cosmo-autosim/0.1.2`,
`$HOME/ctxc`, and REC W17 DBs) completely untouched and read-only (`--ro-bind`).
Runs every VigilODE AutoSim job inside an outer network-less `bwrap` container with
`/opt/vigilode/autosim_evolution_bench` mounted read-only so agent-generated `simulation.py`
programs execute the real compiled Rust VigilODE solver inside AutoSim's own inner `bwrap`
evaluator sandbox, writing verified native `kb.sqlite` and `event.json` provenance.
"""

from __future__ import annotations

import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
from typing import Any

import numpy as np

from .residual_oracle import autosim_stiff_coupled_trajectory

RUNTIME_DIR = Path.home() / ".local/opt/cosmo-autosim/0.1.2"
NODE_BIN = Path.home() / ".nvm/versions/node/v22.22.0/bin/node"
SITE_PACKAGES = Path.home() / ".local/lib/python3.12/site-packages"
EXPECTED_VERSION = "0.1.2"
EXPECTED_UPSTREAM = "8f0032876af2f2e016c39d44746590cfbeb2adaa"
EXPECTED_LOCK_SHA = "f1f4650b4d05fc6e4cf370cc9b596938842f7db53cec4734b87206851fab8094"

# Fixed dev-only trajectory set (zero holdout/confirmatory access!)
VIGILODE_AUTOSIM_CASES: list[tuple[tuple[float, float], float, str]] = [
    ((1.2, -0.5), 0.15, "train"),
    ((0.8, 0.9), 0.35, "train"),
    ((-0.9, 0.6), 0.55, "train"),
    ((1.5, -0.3), 0.75, "train"),
    ((1.0, -0.7), 0.25, "val"),
    ((0.6, 1.1), 0.50, "val"),
    ((-0.7, -0.8), 0.70, "val"),
    ((1.3, 0.4), 0.30, "test"),
    ((-1.1, 0.9), 0.65, "test"),
]
VIGILODE_DT = 0.02
VIGILODE_HORIZON = 24


def file_sha256(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def inspect_shared_autosim_runtime() -> dict[str, Any]:
    """Read-only verification of the pinned SakanaAI/AutoSim 0.1.2 runtime."""
    pkg = RUNTIME_DIR / "node_modules/@sakana-ai/autosim"
    lock_file = RUNTIME_DIR / "package-lock.json"
    if not NODE_BIN.is_file() or not Path("/usr/bin/bwrap").is_file() or not lock_file.is_file():
        return {"ok": False, "reason": "MISSING_RUNTIME_OR_BWRAP"}
    lock_sha = file_sha256(lock_file)
    version = json.loads((pkg / "package.json").read_text(encoding="utf-8"))["version"]
    return {
        "ok": lock_sha == EXPECTED_LOCK_SHA and version == EXPECTED_VERSION,
        "version": version,
        "reviewed_source": EXPECTED_UPSTREAM,
        "lock_sha256": lock_sha,
        "eval_sha256": file_sha256(pkg / "py/autosim_eval/sandbox.py"),
        "cli_sha256": file_sha256(pkg / "dist/cli/main.js"),
        "shared_mcp_scope": "REC W17 manufactured benchmark only (BLOCKED_SHARED_REC_ONLY_SCOPE — untouched)",
    }


def _run_outer_bwrap(
    job: Path,
    bench_bin: Path,
    argv: list[str],
    name: str,
    *,
    timeout: int = 180,
    stdin: bytes = b"",
) -> str:
    info = inspect_shared_autosim_runtime()
    if not info.get("ok"):
        raise RuntimeError(f"BLOCKED_RUNTIME: {info}")
    if any(os.getenv(k) for k in ("AUTOSIM_TEST_SANDBOX", "AUTOSIM_AGENT_SANDBOX")):
        raise RuntimeError("BLOCKED_SANDBOX_OVERRIDE")

    cmd = [
        "/usr/bin/bwrap",
        "--die-with-parent",
        "--unshare-all",
        "--new-session",
        "--clearenv",
        "--ro-bind", "/usr", "/usr",
        "--symlink", "usr/bin", "/bin",
        "--symlink", "usr/lib", "/lib",
        "--symlink", "usr/lib64", "/lib64",
        "--dev", "/dev",
        "--proc", "/proc",
        "--tmpfs", "/tmp",
        "--dir", "/tmp/home",
        "--ro-bind", str(NODE_BIN), "/tools/node",
        "--ro-bind", str(RUNTIME_DIR), "/opt/rt",
        "--ro-bind", str(bench_bin.resolve()), "/opt/vigilode/autosim_evolution_bench",
        "--bind", str(job.resolve()), "/job",
        "--chdir", "/job",
    ]
    if SITE_PACKAGES.is_dir():
        cmd += ["--ro-bind", str(SITE_PACKAGES), "/usr/local/lib/python3.12/dist-packages"]

    env_map = {
        "HOME": "/tmp/home",
        "PATH": "/tools:/opt/rt/node_modules/.bin:/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "AUTOSIM_EVAL_PYTHON": "/usr/bin/python3",
        "AUTOSIM_EVAL_CPU_SECONDS": "45",
        "AUTOSIM_EVAL_WALL_SECONDS": "75",
        "PYTHONDONTWRITEBYTECODE": "1",
        "MPLCONFIGDIR": "/tmp/mpl",
        "AUTOSIM_AGENT_BUDGET_SECONDS": "45",
    }
    for k, v in env_map.items():
        cmd += ["--setenv", k, v]

    out_log = job.parent / f"{job.name}-{name}.log"
    err_log = job.parent / f"{job.name}-{name}.err"
    with out_log.open("wb") as fout, err_log.open("wb") as ferr:
        proc = subprocess.run(
            cmd + ["--"] + argv,
            input=stdin,
            stdout=fout,
            stderr=ferr,
            timeout=timeout,
            env={"PATH": "/usr/bin:/bin"},
        )
    if proc.returncode != 0:
        err_tail = err_log.read_text(encoding="utf-8", errors="replace")[-1200:]
        raise RuntimeError(f"AutoSim outer bwrap '{name}' failed (exit {proc.returncode}): {err_tail}")
    return out_log.read_text(encoding="utf-8", errors="replace")


def probe_outer_and_inner_bwrap(job: Path, bench_bin: Path) -> dict[str, Any]:
    s = _run_outer_bwrap(
        job,
        bench_bin,
        [
            "/bin/sh",
            "-ec",
            """
test ! -d /home && test ! -e /dev/nvidia0
test ! -e /sys && test ! -e /root
! touch /opt/rt/.write-test 2>/dev/null
! touch /opt/vigilode/autosim_evolution_bench 2>/dev/null
bwrap --ro-bind / / --unshare-net true
/opt/vigilode/autosim_evolution_bench --autosim-rollout '{"mode":"Numerical","y0":[1.0,-0.5],"coupling":0.25,"dt":0.02,"n_steps":2}' >/dev/null
python3 -c 'import numpy, os; print(os.readlink("/proc/self/ns/net"))'
autosim --version
""",
        ],
        "sandbox_probe",
    )
    lines = [ln.strip() for ln in s.strip().splitlines() if ln.strip()]
    net_ns, ver = lines[-2], lines[-1]
    if net_ns == os.readlink("/proc/self/ns/net") or ver != EXPECTED_VERSION:
        raise RuntimeError(f"BLOCKED_SANDBOX_PROBE: {lines}")
    return {
        "outer_network_namespace": net_ns,
        "inner_bwrap_verified": True,
        "vigilode_rust_binary_ro_verified": True,
        "autosim_version": ver,
    }


def compile_vigilode_rollout_program(proposal: dict[str, Any]) -> str:
    """Compile a typed VigilODE proposal into a self-contained AutoSim `simulation.py`
    that invokes the read-only compiled Rust binary `/opt/vigilode/autosim_evolution_bench`."""
    mode = proposal["mode"]
    payload_template = {k: v for k, v in proposal.items() if k != "label"}
    return f'''# MODEL-FAMILY: vigilode-rust-native-solver
# MODEL-MODE: {mode}
# MODEL-SPEC: {json.dumps(payload_template, sort_keys=True)}
import json
import subprocess
import numpy as np


def rollout(initial_window, scalars, dt, n_steps, static_fields=None):
    arr = np.asarray(initial_window, dtype=np.float64)
    # AutoSim passes shape (T_in, C, ...) or (T_in, ...) with channels (u, v)
    last = arr[-1].reshape(-1)
    y0 = [float(last[0]), float(last[1])]
    coupling = float(np.asarray(scalars, dtype=np.float64).reshape(-1)[0])
    req = {repr(payload_template)}
    req["y0"] = y0
    req["coupling"] = coupling
    req["dt"] = float(dt)
    req["n_steps"] = int(n_steps)
    proc = subprocess.run(
        ["/opt/vigilode/autosim_evolution_bench", "--autosim-rollout", json.dumps(req)],
        capture_output=True,
        text=True,
        check=True,
    )
    data = json.loads(proc.stdout)
    traj = np.asarray(data["trajectory"], dtype=np.float64)
    return traj.reshape((int(n_steps),) + arr.shape[1:])
'''


AGENT_SCRIPT_TEMPLATE = '''#!/usr/bin/python3
"""Deterministic VigilODE typed AutoSim proposer inside outer/inner bwrap."""
from pathlib import Path
import json, math, re, sys

prompt = sys.stdin.read()
first = prompt.strip().splitlines()[0]
folder = Path(__file__).resolve().parent
proposals = json.loads((folder / "programs.json").read_text())
ids = sorted(set(re.findall(r"\\bvigilode_stiff-[sv]\\d+\\b", prompt)), key=lambda x: int(x.rsplit("-", 1)[1][1:]))
parent = ids[-1] if ids else None
cursor = folder / "cursor"
i = int(cursor.read_text()) if cursor.exists() else 0

if first.startswith("# Review the work so far"):
    print(
        "### DESCRIPTION\\nVigilODE native Rust stiff coupled oscillator.\\n\\n"
        "### SELECTION\\nEvaluate the next typed solver proposal.\\n\\n"
        "### CHANGE\\nreplace_mechanism: test compiled VigilODE solver config.\\n\\n"
        "### PARENT\\n" + (parent or "none")
    )
elif first.startswith(("# Write the summary for", "# Record what was tried")):
    Path("reply.md").write_text(
        "Native Rust VigilODE rollout evaluated under AutoSim bwrap isolation.\\n\\n"
        "STRUCTURE: family=vigilode-native; scheme=rust-solver; state=u,v; terms=stiff-coupled; mechanistic=yes\\n"
        "MODEL-KIND: replace_mechanism\\nDECLARATION: development-only isolated AutoSim run\\n"
    )
else:
    p = proposals[i]
    # Closure AutoSim-feedback iteration: parse the exact parent simulation's
    # `rollout RMSE — val(selection)=...` (NEVER the persistence baseline!)
    # and explicitly tighten the decoupled `closure_rtol` knob (keeping F01's inner
    # `stage_safety = 1e-4` fixed and independent).
    if p.get("feedback") and i == 2:
        m = re.search(r"rollout RMSE[^\\n]*val\\(selection\\)=([0-9.eE+-]+)", prompt)
        if not m:
            raise ValueError("missing parent simulation rollout RMSE val(selection) in AutoSim prompt")
        prev_rmse = float(m.group(1))
        (folder / "feedback_rmse.txt").write_text(repr(prev_rmse))
        # Adaptive log-step tightening of decoupled outer closure_rtol driven by real parent valRmse
        new_rtol = 1e-7 if prev_rmse > 1e-8 else 1e-8
        p["program"] = p["program"].replace("__FEEDBACK_RTOL__", repr(new_rtol))
        p["label"] = f"AutoSim-feedback tightened decoupled closure_rtol={new_rtol:g} (stage_safety=1e-4 fixed) from parent valRmse={prev_rmse:.3e}"
    if "candidate.json" in prompt:
        Path("candidate.json").write_text(json.dumps({"schema": "autosim.candidate-choice/v1", "kind": "inline"}))
    if "proposal.json" in prompt:
        obs = sorted(set(re.findall(r"\\bvigilode_stiff-o-[0-9a-f]{8,}\\b", prompt)))[:2]
        Path("proposal.json").write_text(
            json.dumps(
                {
                    "parentSimulationIds": [parent] if parent else [],
                    "observationIds": obs or ["none"],
                    "hypothesis": "Typed VigilODE solver configuration reduces matched-error trajectory defect.",
                    "change": p["label"],
                    "expectedChanges": {"valRmse": "decrease"},
                }
            )
        )
    prefix = f"# PARENT: {parent}\\n" if parent and "proposal.json" in prompt else ""
    Path("simulation.py").write_text(prefix + p["program"])
    cursor.write_text(str(i + 1))
'''


def run_native_autosim_mode(
    mode: str,
    job_dir: Path,
    bench_bin: Path,
) -> dict[str, Any]:
    """Execute a genuine SakanaAI/AutoSim `0.1.2` `problem new` + `run` campaign for
    `mode` (`Numerical`, `Closure`, or `Discovery`) using the 50-digit exact oracle dataset
    and the read-only compiled Rust VigilODE solver binary."""
    if mode not in ("Numerical", "Closure", "Discovery"):
        raise ValueError(f"unsupported mode: {mode}")
    job = Path(job_dir)
    if job.exists():
        shutil.rmtree(job)
    job.mkdir(parents=True)

    probe = probe_outer_and_inner_bwrap(job, bench_bin)

    # 1. Generate 50-digit independent Decimal exact reference trajectories
    u_rows, v_rows, coup_rows, split_rows = [], [], [], []
    for y0, c_val, sp in VIGILODE_AUTOSIM_CASES:
        traj = autosim_stiff_coupled_trajectory(y0, c_val, VIGILODE_DT, VIGILODE_HORIZON)
        u_rows.append([pt[0] for pt in traj])
        v_rows.append([pt[1] for pt in traj])
        coup_rows.append(c_val)
        split_rows.append(sp)

    raw = job / "input"
    raw.mkdir()
    np.savez(
        raw / "data.npz",
        u=np.asarray(u_rows, dtype=np.float64),
        v=np.asarray(v_rows, dtype=np.float64),
        coupling=np.asarray(coup_rows, dtype=np.float64),
        split=np.asarray(split_rows),
    )
    draft = {
        "schema": "autosim-problem/1",
        "id": "vigilode_stiff",
        "fields": {"u": {"unit": "1"}, "v": {"unit": "1"}},
        "scalars": {"coupling": {"unit": "1"}},
        "dt": VIGILODE_DT,
        "description": "Development-only 2D stiff coupled ODE benchmark with 50-digit exact matrix-exponential oracle.",
        "windows": {"input": 1, "horizon": VIGILODE_HORIZON, "perTrajectory": "first"},
        "split": {"rule": "column", "key": "split"},
    }
    (raw / "draft.json").write_text(json.dumps(draft, indent=2), encoding="utf-8")

    _run_outer_bwrap(
        job,
        bench_bin,
        ["autosim", "problem", "new", "--data", "input/data.npz", "--draft", "input/draft.json", "--out", "app"],
        "scaffold",
    )
    shutil.rmtree(raw)

    # 2. Prepare mode-specific typed VigilODE Rust proposals
    if mode == "Numerical":
        proposals = [
            {
                "mode": "Numerical",
                "scheme": "ref_alloc",
                "label": "Reference allocating band_as_dense + Rodas5p",
                "feedback": False,
            },
            {
                "mode": "Numerical",
                "scheme": "f06_preallocated",
                "label": "F06 zero-allocation PreallocatedBandDenseWorkspace + Rodas5p (bitwise parity)",
                "feedback": False,
            },
        ]
    elif mode == "Closure":
        proposals = [
            {
                "mode": "Closure",
                "theta_pc": 0.75,
                "stage_safety": 1e-4,
                "closure_rtol": 1e-3,
                "projection_dim": 8,
                "poly_degree": 1,
                "label": "F01 closure_rtol=1e-3 (stage_safety=1e-4 fixed, seed 0)",
                "feedback": False,
            },
            {
                "mode": "Closure",
                "theta_pc": 0.75,
                "stage_safety": 1e-4,
                "closure_rtol": 1e-5,
                "projection_dim": 10,
                "poly_degree": 1,
                "label": "F01 closure_rtol=1e-5 (stage_safety=1e-4 fixed, seed 1)",
                "feedback": False,
            },
            {
                "mode": "Closure",
                "theta_pc": 0.75,
                "stage_safety": 1e-4,
                "closure_rtol": "__FEEDBACK_RTOL__",
                "projection_dim": 10,
                "poly_degree": 1,
                "label": "F01 AutoSim-feedback adaptive decoupled closure_rtol",
                "feedback": True,
            },
        ]
    else:  # Discovery (quarantined)
        proposals = [
            {
                "mode": "Discovery",
                "gamma": 0.25,
                "stiff_proj": False,
                "label": "Quarantined perturbed gamma=0.25 (breaks order-2 & L-stability; mass=None)",
                "feedback": False,
            },
            {
                "mode": "Discovery",
                "gamma": 0.5,
                "stiff_proj": False,
                "label": "Quarantined F02/F03 exact dyadic L-stable Kutta38-RosW43L (gamma=1/2; mass=None ODE rollout)",
                "feedback": False,
            },
        ]

    adapter = job / "adapter"
    adapter.mkdir()
    agent_path = adapter / "agent"
    agent_path.write_text(AGENT_SCRIPT_TEMPLATE, encoding="utf-8")
    agent_path.chmod(0o755)
    agent_sha = file_sha256(agent_path)

    compiled = []
    for p in proposals:
        prog = compile_vigilode_rollout_program(
            {k: v for k, v in p.items() if k not in ("feedback",)}
        )
        # Restore placeholder string if feedback
        if p.get("feedback"):
            prog = prog.replace("'__FEEDBACK_RTOL__'", "__FEEDBACK_RTOL__").replace('"__FEEDBACK_RTOL__"', "__FEEDBACK_RTOL__")
        compiled.append({"feedback": bool(p.get("feedback")), "label": p["label"], "program": prog})
    (adapter / "programs.json").write_text(json.dumps(compiled, indent=2), encoding="utf-8")

    # 3. Execute real SakanaAI/AutoSim `0.1.2` run
    _run_outer_bwrap(
        job,
        bench_bin,
        [
            "autosim",
            "run",
            "--app", "app",
            "--datasets", "vigilode_stiff",
            "--agent", "/job/adapter/agent",
            "--iterations", str(len(proposals)),
            "--no-analysis-content",
            "--solved-rmse", "0",
            "--kb", "runs/vigilode_stiff/kb.sqlite",
        ],
        "run",
        timeout=240,
    )

    # 4. Read-only native KB audit + bwrap event provenance verification
    run_root = job / "runs/vigilode_stiff"
    kb_path = run_root / "kb.sqlite"
    kb_sha = file_sha256(kb_path)
    records = []
    all_bwrap = True
    with sqlite3.connect(kb_path.resolve().as_uri() + "?mode=ro", uri=True) as db:
        if db.execute("PRAGMA integrity_check").fetchone() != ("ok",):
            raise RuntimeError("damaged AutoSim kb.sqlite")
        marks = db.execute(
            """SELECT e.iteration, e.attemptId, e.simulationId, e.parentId, s.metrics, s.mcTier
               FROM exploration_marks e LEFT JOIN simulations s ON s.id = e.simulationId
               WHERE e.datasetId='vigilode_stiff' ORDER BY e.iteration"""
        ).fetchall()
        for it, att_id, sim_id, parent_id, metrics_s, tier in marks:
            ev_path = run_root / "attempts" / att_id / "event.json"
            event = json.loads(ev_path.read_text(encoding="utf-8"))
            sbx = event.get("executionProvenance", {}).get("sandbox", {})
            bwrap_ok = sbx.get("actual") is True and sbx.get("reason") == "bwrap"
            agent_ok = event.get("executionProvenance", {}).get("resolvedCommandSha256") == agent_sha
            if not (bwrap_ok and agent_ok):
                all_bwrap = False
            ev = event.get("eval", {})
            val_rmse = ev.get("valRmse")
            admitted = bool(
                sim_id
                and event.get("decision", {}).get("admitted")
                and all(ev.get(k) is True for k in ("ran", "shapeOk", "finite"))
                and isinstance(val_rmse, (int, float))
                and math.isfinite(val_rmse)
            )
            records.append(
                {
                    "iteration": int(it),
                    "attempt_id": att_id,
                    "native_simulation_id": sim_id,
                    "parent_id": parent_id,
                    "label": proposals[int(it)]["label"],
                    "feedback_driven": bool(proposals[int(it)].get("feedback")),
                    "native_admitted": admitted,
                    "mc_tier": tier,
                    "val_rmse": val_rmse,
                    "persistence_val_rmse": ev.get("controlPersistenceValRmse"),
                    "bwrap_verified": bwrap_ok,
                    "agent_sha_verified": agent_ok,
                    "event_sha256": file_sha256(ev_path),
                    "metrics_db": json.loads(metrics_s) if metrics_s else None,
                }
            )

    admitted_count = sum(1 for r in records if r["native_admitted"])
    feedback_parsed_rmse = None
    feedback_matches_parent = None
    fb_file = job / "adapter/feedback_rmse.txt"
    if fb_file.is_file():
        feedback_parsed_rmse = float(fb_file.read_text(encoding="utf-8").strip())
        # Verify the parsed RMSE equals the actual parent simulation's val_rmse (NEVER persistence!)
        parent_val = records[1]["val_rmse"] if len(records) >= 2 else None
        feedback_matches_parent = (
            parent_val is not None
            and abs(feedback_parsed_rmse - float(parent_val)) <= 1e-15 * max(1.0, abs(float(parent_val)))
        )
        if not feedback_matches_parent:
            raise RuntimeError(
                f"AutoSim-feedback parsed RMSE {feedback_parsed_rmse!r} did not match parent simulation val_rmse {parent_val!r}"
            )
    return {
        "schema": "vigilode.autosim.native_run.v1",
        "execution_route": "sakana_autosim_0.1.2_native_kb",
        "shared_mcp_route": "BLOCKED_SHARED_REC_ONLY_SCOPE",
        "mode": mode,
        "job_dir": str(job),
        "kb_path": str(kb_path),
        "kb_sha256": kb_sha,
        "data_sha256": file_sha256(job / "app/data/vigilode_stiff/trajectories.npz"),
        "agent_sha256": agent_sha,
        "bench_binary_sha256": file_sha256(bench_bin),
        "probe": probe,
        "all_bwrap_verified": all_bwrap,
        "iterations": len(records),
        "admitted_count": admitted_count,
        "feedback_parsed_val_rmse": feedback_parsed_rmse,
        "feedback_matches_parent_simulation": feedback_matches_parent,
        "records": records,
    }
