"""E0b: rerun the recorded N06 binaries once each and compare bitwise with the stored records; recompute ledgers.
Usage: e0b_rerun.py <outdir> [--rc2]. Runs on one core; no writes outside <outdir>."""
import hashlib, json, os, subprocess as S, sys, time
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
R2 = AUDIT_ROOT + "/research/vigilode_r2/R2-N06"
out = sys.argv[1]; os.makedirs(out, exist_ok=True)
EX = {"candidate": "/home/cosmosapjw/.cargo-targets/vigilode-r2-n06-current-20261201/measurement/examples/r2_n06_sphere",
      "RC2": "/home/cosmosapjw/.cargo-targets/vigilode-r2-n06-rc2-20261201/measurement/examples/r2_n06_sphere"}
REC = {"candidate": "9fd3483b7d66b9fdabf33ccfcca1e6581e61ab15ec330e7ba565b6474c7bc52d", "RC2": "ccc3c66f59b3f950b77188412446db684e16d8f7ba7dcda067f1668fefd19c00"}
def sha(p): return hashlib.sha256(open(p, "rb").read()).hexdigest()
CORE = os.environ.get("AUDIT_CORE", "3")
def run(arm, nt, np_, tol, cap):
    e = EX[arm]; assert sha(e) == REC[arm]
    cmd = ["taskset", "-c", CORE, e, str(nt), str(np_), str(tol), arm, "solve"]
    t = time.monotonic(); p = S.run(cmd, capture_output=True, text=True, timeout=cap, env={**os.environ, "RAYON_NUM_THREADS": "1", "OPENBLAS_NUM_THREADS": "1"})
    w = time.monotonic() - t
    return p, w
def ledger(z, name):
    c = z["counters"]; return {
        "attempts==accepted+rejected": z["attempts"] == z["accepted"] + z["rejected"],
        "callback_rhs==rhs_calls": z["callback_rhs"] == c["rhs_calls"],
        "callback_jvp==jvp_calls": z["callback_jvp"] == c["jvp_calls"],
        "accepted_steps_counter==accepted": c["accepted_steps"] == z["accepted"]}
res = {}
jobs = [("candidate", nt, np_, t, 60) for nt, np_ in ((64, 128), (96, 192)) for t in (1e-4, 1e-6)]
if "--rc2" in sys.argv: jobs.append(("RC2", 64, 128, 1e-6, 300))
for arm, nt, np_, tol, cap in jobs:
    key = f"{arm}_{nt}_{tol:.0e}"
    p, w = run(arm, nt, np_, tol, cap)
    rec = json.load(open(f"{R2}/campaign01/cal_{arm}_{nt}_{tol:.0e}.stdout"))["result"]
    new = json.loads(p.stdout)["result"]
    open(f"{out}/{key}.stdout", "w").write(p.stdout)
    same_end = new["endpoint"] == rec["endpoint"]
    same_cnt = {k: new[k] == rec[k] for k in ("accepted", "rejected", "attempts", "callback_rhs", "callback_jvp", "counters", "success")}
    res[key] = {"wall_s": round(w, 3), "recorded_wall_s": json.load(open(f"{R2}/campaign01/cal_{arm}_{nt}_{tol:.0e}.stdout"))["wall_ns"] / 1e9,
                "endpoint_bitwise_equal": same_end, "counters_equal": same_cnt, "ledger": ledger(new, key),
                "exit": p.returncode, "binary_sha256": REC[arm], "stdout_sha256": hashlib.sha256(p.stdout.encode()).hexdigest()}
    print(key, res[key]["wall_s"], same_end, all(same_cnt.values()), res[key]["ledger"], flush=True)
json.dump({"core": CORE, "load1": os.getloadavg(), "runs": res}, open(f"{out}/SUMMARY.json", "w"), indent=1)
