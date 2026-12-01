"""E4: public-API work/precision of the UC-S1 sphere problem. Usage: e4_run.py <sphere_wp binary> <scratch dump dir> <out json> <e2 dir> [core]"""
import json, os, subprocess as S, sys, time, hashlib, numpy as np
BIN, DUMP, OUT, E2 = sys.argv[1:5]; CORE = sys.argv[5] if len(sys.argv) > 5 else "7"
os.makedirs(DUMP, exist_ok=True); rows = []
def w(a, b): return float(np.max(np.abs(a - b) / (.001 + np.abs(b))))
ref = {nt: np.fromfile(f"{E2}/cv_{nt}_1e-13.bin") for nt in (64, 96)}
GR = {64: 128, 96: 192}
def run(nt, arm, rtol, reps, cap):
    np_ = GR[nt]; dump = f"{DUMP}/{arm}_{nt}_{rtol:.0e}.bin"
    cmd = ["taskset", "-c", CORE, BIN, str(nt), str(np_), arm, str(rtol), str(reps), dump]
    env = {**os.environ, "RAYON_NUM_THREADS": "1", "OPENBLAS_NUM_THREADS": "1", "OMP_NUM_THREADS": "1"}
    load0 = os.getloadavg()[0]; t = time.monotonic()
    try: p = S.run(["perf", "stat", "-e", "instructions:u", "-x", ",", "-o", dump + ".perf"] + cmd, capture_output=True, text=True, timeout=cap, env=env)
    except S.TimeoutExpired: return {"arm": arm, "nt": nt, "rtol": rtol, "reps": reps, "timeout": cap}
    el = time.monotonic() - t
    if p.returncode != 0 or not p.stdout.strip(): return {"arm": arm, "nt": nt, "rtol": rtol, "exit": p.returncode, "stderr": p.stderr[-300:]}
    d = json.loads(p.stdout.strip().splitlines()[-1]); ins = None
    for l in open(dump + ".perf"):
        if "instructions" in l:
            try: ins = float(l.split(",")[0]) / reps
            except ValueError: pass
    d.update({"elapsed_s": el, "instructions_u_per_run": ins, "load1_before": load0, "dump_sha256": hashlib.sha256(open(dump, "rb").read()).hexdigest() if os.path.exists(dump) else None})
    if os.path.exists(dump): d["E"] = w(np.fromfile(dump), ref[nt])
    return d
plan = []
for nt in (64, 96):
    for arm in ("sparse", "p2sep", "banded"):
        for rt in (1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8): plan.append((nt, arm, rt, 3, 900))
    for rt in (1e-9, 1e-10): plan.append((nt, "sparse", rt, 3, 900))
    plan.append((nt, "p2sep", 1e-9, 3, 900))
plan.append((64, "mf", 1e-6, 1, 900))
if os.environ.get("E4_ONLY"): plan = [p for p in plan if p[1] in os.environ["E4_ONLY"].split(",")]
for job in plan:
    r = run(*job); rows.append(r); print(job, {k: (round(v, 4) if isinstance(v, float) else v) for k, v in r.items() if k in ("accepted", "rejected", "wall_s", "E", "lin_fail", "timeout", "exit", "instructions_u_per_run", "route", "cpu_s")}, flush=True)
    json.dump({"core": CORE, "rows": rows, "ref": "CVODE BDF+KLU rtol 1e-13 (cross-checked with Radau, see E3.json)"}, open(OUT, "w"), indent=1)
