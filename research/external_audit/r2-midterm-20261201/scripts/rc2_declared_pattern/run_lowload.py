"""Low-load CPU comparison of the RC2 declared-pattern route (RC2 source build) with HEAD sparse direct and HEAD default (banded), alternated; a row counts only if the 1-minute load is <= 8 at both ends.
Usage: run_lowload.py <rc2 binary> <sphere_wp binary> <reference dir> <out json> [core]. Waits up to 40 minutes for a quiet window before each process."""
import json, os, statistics as st, subprocess as S, sys, time
RC2, WP, REF, OUT = sys.argv[1:5]; CORE = sys.argv[5] if len(sys.argv) > 5 else "7"; LIMIT = 8.0; GR = {64: 128, 96: 192}; rows = []
def wait():
    t = time.monotonic()
    while os.getloadavg()[0] > LIMIT and time.monotonic() - t < 2400: time.sleep(15)
def perf(cmd):
    wait(); l0 = os.getloadavg()[0]; p = S.run(cmd, capture_output=True, text=True, timeout=600, env={**os.environ, "RAYON_NUM_THREADS": "1", "OMP_NUM_THREADS": "1"}); return p, l0, os.getloadavg()[0]
for rnd in range(3):
    for nt in (64, 96):
        for rt in ("1e-4", "1e-6"):
            for arm, cmd in (("rc2_declared", ["taskset", "-c", CORE, RC2, str(nt), str(GR[nt]), rt, "1", f"{REF}/cv_{nt}_1e-13.bin"]), ("head_banded", ["taskset", "-c", CORE, WP, str(nt), str(GR[nt]), "banded", rt, "1", "-"]), ("head_sparse", ["taskset", "-c", CORE, WP, str(nt), str(GR[nt]), "sparse", rt, "3", "-"])):
                p, l0, l1 = perf(cmd)
                if p.returncode != 0 or not p.stdout.strip(): rows.append({"round": rnd, "arm": arm, "nt": nt, "rtol": rt, "exit": p.returncode}); continue
                d = json.loads(p.stdout.strip().splitlines()[-1]); rows.append({"round": rnd, "arm": arm, "nt": nt, "rtol": rt, "cpu_s_median": st.median(d["cpu_s"]), "accepted": d["accepted"], "load1_before": l0, "load1_after": l1, "eligible": l0 <= LIMIT and l1 <= LIMIT})
                json.dump({"limit": LIMIT, "rows": rows}, open(OUT, "w"), indent=1)
summary = []
for nt in (64, 96):
    for rt in ("1e-4", "1e-6"):
        g = lambda a: [r for r in rows if r.get("eligible") and r["arm"] == a and r["nt"] == nt and r["rtol"] == rt]
        a, b, c = g("rc2_declared"), g("head_banded"), g("head_sparse"); ra = [x["cpu_s_median"] / y["cpu_s_median"] for x, y in zip(a, c) if x["round"] == y["round"]]; rb = [x["cpu_s_median"] / y["cpu_s_median"] for x, y in zip(b, c) if x["round"] == y["round"]]
        summary.append({"nt": nt, "rtol": rt, "rounds": len(ra), "rc2_over_head_sparse_cpu": {"median": st.median(ra), "range": [min(ra), max(ra)]} if ra else None, "head_banded_over_head_sparse_cpu": {"median": st.median(rb), "range": [min(rb), max(rb)]} if rb else None})
json.dump({"limit": LIMIT, "rows": rows, "summary": summary}, open(OUT, "w"), indent=1); print(json.dumps(summary))
