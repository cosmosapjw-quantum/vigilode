"""E5L: low-load repeat of E5b (preregistration change log item 10): interleaved System/arena comparison with load recorded for every round.
Usage: e5l_lowload.py <alloc_cost> <out json> [core] [rounds]"""
import hashlib, json, os, statistics as st, subprocess as S, sys, time
BIN, OUT = sys.argv[1], sys.argv[2]; CORE = sys.argv[3] if len(sys.argv) > 3 else "9"; ROUNDS = int(sys.argv[4]) if len(sys.argv) > 4 else 8; LIMIT = 8.0
def wait_quiet(t_max=900):
    t = time.monotonic()
    while os.getloadavg()[0] > LIMIT and time.monotonic() - t < t_max: time.sleep(10)
def one(nt, np_, mode, kind, reps):
    p = S.run(["perf", "stat", "-e", "page-faults,instructions:u", "-x", ",", "-o", "/dev/stderr", "taskset", "-c", CORE, BIN, str(nt), str(np_), "1e-06", mode, str(reps), kind], capture_output=True, text=True, timeout=1800)
    if p.returncode != 0 or not p.stdout.strip(): raise SystemExit("failed " + p.stderr[-300:])
    ev = {}
    for l in p.stderr.splitlines():
        f = l.split(",")
        if len(f) > 2 and f[0].replace(".", "").isdigit(): ev[f[2].split(":")[0]] = float(f[0])
    d = json.loads(p.stdout.strip().splitlines()[-1]); return st.median(d["cpu_s"]), ev.get("page-faults"), ev.get("instructions")
out = {"binary_sha256": hashlib.sha256(open(BIN, "rb").read()).hexdigest(), "core": CORE, "load_limit": LIMIT, "rows": []}
for nt, np_, kind, reps in ((64, 128, "full", 4), (96, 192, "full", 3), (64, 128, "factor", 6), (96, 192, "factor", 4)):
    rounds = []
    for k in range(ROUNDS):
        wait_quiet(); l0 = os.getloadavg()[0]
        order = ("arena", "system") if k % 2 == 0 else ("system", "arena"); v = {m: one(nt, np_, m, kind, reps) for m in order}; l1 = os.getloadavg()[0]
        rounds.append({"round": k, "order": order, "cpu_arena": v["arena"][0], "cpu_system": v["system"][0], "ratio": v["system"][0] / v["arena"][0], "page_faults": {m: v[m][1] for m in v}, "load1_before": l0, "load1_after": l1, "eligible": l0 <= LIMIT and l1 <= LIMIT})
    q = sorted(r["ratio"] for r in rounds if r["eligible"])
    out["rows"].append({"nt": nt, "kind": kind, "reps_per_process": reps, "rounds": rounds, "eligible_rounds": len(q), "ratio_median": st.median(q) if q else None, "ratio_iqr": [q[len(q) // 4], q[3 * len(q) // 4]] if q else None, "ratio_min_max": [q[0], q[-1]] if q else None})
    print({k: v for k, v in out["rows"][-1].items() if k != "rounds"}, flush=True); json.dump(out, open(OUT, "w"), indent=1)
