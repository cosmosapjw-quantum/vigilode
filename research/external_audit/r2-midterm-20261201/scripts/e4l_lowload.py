"""E4L: low-load repeat of E4 (preregistration change log item 9). Arms are interleaved by round; a row counts only when the 1-minute load is <= 8 at both ends.
Usage: e4l_lowload.py <sphere_wp> <cvode_sphere> <scratch dir> <e2 reference dir> <out json> [core]"""
import hashlib, json, os, subprocess as S, sys, time, numpy as np
WP, CV, DUMP, E2, OUT = sys.argv[1:6]; CORE = sys.argv[6] if len(sys.argv) > 6 else "7"
os.makedirs(DUMP, exist_ok=True); GR = {64: 128, 96: 192}; LIMIT = 8.0
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
def w(a, b): return float(np.max(np.abs(a - b) / (.001 + np.abs(b))))
ref = {nt: np.fromfile(f"{E2}/cv_{nt}_1e-13.bin") for nt in (64, 96)}
ENV = {**os.environ, "RAYON_NUM_THREADS": "1", "OPENBLAS_NUM_THREADS": "1", "OMP_NUM_THREADS": "1"}
def wait_quiet(t_max=900):
    t = time.monotonic()
    while os.getloadavg()[0] > LIMIT and time.monotonic() - t < t_max: time.sleep(10)
def perf(cmd, tag, cap):
    wait_quiet(); l0 = os.getloadavg()[0]; pf = f"{DUMP}/{tag}.perf"; t = time.monotonic()
    p = S.run(["perf", "stat", "-e", "instructions:u,page-faults", "-x", ",", "-o", pf] + cmd, capture_output=True, text=True, timeout=cap, env=ENV)
    el = time.monotonic() - t; l1 = os.getloadavg()[0]; ev = {}
    for l in open(pf):
        f = l.split(",")
        if len(f) > 2 and f[0].replace(".", "").isdigit(): ev[f[2].split(":")[0]] = float(f[0])
    return p, {"load1_before": l0, "load1_after": l1, "eligible": l0 <= LIMIT and l1 <= LIMIT, "elapsed_s": el, "instructions_u_process": ev.get("instructions"), "page_faults_process": ev.get("page-faults")}
rows = []
def save(): json.dump({"core": CORE, "load_limit": LIMIT, "binaries": {"sphere_wp": sha(WP), "cvode_sphere": sha(CV)}, "reference": "CVODE BDF+KLU rtol 1e-13 (cross-checked with Radau, E3.json)", "rows": rows}, open(OUT, "w"), indent=1)
def vig(nt, arm, rt, reps, rnd, cap=900):
    tag = f"{arm}_{nt}_{rt:.0e}_{rnd}"; dump = f"{DUMP}/{tag}.bin"
    p, m = perf(["taskset", "-c", CORE, WP, str(nt), str(GR[nt]), arm, str(rt), str(reps), dump], tag, cap)
    if p.returncode != 0 or not p.stdout.strip(): rows.append({"arm": arm, "nt": nt, "rtol": rt, "round": rnd, "exit": p.returncode, "stderr": p.stderr[-200:], **m}); save(); return
    d = json.loads(p.stdout.strip().splitlines()[-1])
    r = {"arm": arm, "nt": nt, "rtol": rt, "round": rnd, "reps": reps, "cpu_s": d.get("cpu_s"), "wall_s": d.get("wall_s"), "accepted": d.get("accepted"), "rejected": d.get("rejected"), "lin_fail": d.get("lin_fail"), "route": d.get("route"), "success": d.get("success"), "error": d.get("error"), "instructions_u_per_run": (m["instructions_u_process"] or 0) / reps, **m}
    if os.path.exists(dump): r["E"] = w(np.fromfile(dump), ref[nt]); r["dump_sha256"] = sha(dump); os.remove(dump)
    rows.append(r); save()
def cvode(nt, rt, rnd):
    tag = f"cvode_{nt}_{rt}_{rnd}"; dump = f"{DUMP}/{tag}.bin"
    p, m = perf(["taskset", "-c", CORE, CV, str(nt), str(GR[nt]), rt, "1e-3", dump], tag, 900)
    if p.returncode != 0 or not p.stdout.strip(): rows.append({"arm": "cvode_klu", "nt": nt, "rtol": float(rt), "round": rnd, "exit": p.returncode, "stderr": p.stderr[-200:], **m}); save(); return
    d = json.loads(p.stdout.strip().splitlines()[-1])
    r = {"arm": "cvode_klu", "nt": nt, "rtol": float(rt), "round": rnd, "cpu_s": [d["cpu_s"]], "steps": d["steps"], "instructions_u_per_run": m["instructions_u_process"], **m}
    if os.path.exists(dump): r["E"] = w(np.fromfile(dump), ref[nt]); os.remove(dump)
    rows.append(r); save()
SP = (1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9, 1e-10); P2 = (1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8, 1e-9); BD = (1e-3, 1e-4, 1e-5, 1e-6, 1e-7, 1e-8)
CVT = ("1e-6", "1e-7", "1e-8", "1e-9", "1e-10", "1e-11")
t0 = time.monotonic()
for rnd in range(5):
    for nt in (64, 96):
        for i, rt in enumerate(SP):
            vig(nt, "sparse", rt, 3, rnd)
            if rt in P2: vig(nt, "p2sep", rt, 3, rnd)
            if rnd < 3 and rt in BD: vig(nt, "banded", rt, 1, rnd)
        if rnd < 3:
            for rt in CVT: cvode(nt, rt, rnd)
    print("round", rnd, "elapsed", round(time.monotonic() - t0), "rows", len(rows), "load", os.getloadavg()[0], flush=True)
vig(64, "mf", 1e-6, 1, 0); print("mf done", round(time.monotonic() - t0), flush=True)
