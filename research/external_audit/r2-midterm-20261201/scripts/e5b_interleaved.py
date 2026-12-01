"""E5b: interleaved System/arena comparison of the full solve_sparse call (user + kernel CPU time) with page-fault counts; robust to host load by alternation."""
import json, os, subprocess as S, sys, statistics as st
BIN, OUT = sys.argv[1], sys.argv[2]; CORE = sys.argv[3] if len(sys.argv) > 3 else "9"; ROUNDS = int(sys.argv[4]) if len(sys.argv) > 4 else 8
def one(nt, np_, mode, kind, reps):
    p = S.run(["perf", "stat", "-e", "page-faults,instructions:u", "-x", ",", "-o", "/dev/stderr", "taskset", "-c", CORE, BIN, str(nt), str(np_), "1e-06", mode, str(reps), kind], capture_output=True, text=True, timeout=1800)
    if p.returncode != 0 or not p.stdout.strip(): raise SystemExit("failed " + p.stderr[-300:])
    pf = [float(l.split(",")[0]) for l in p.stderr.splitlines() if "page-faults" in l]
    return json.loads(p.stdout.strip().splitlines()[-1]), (pf[0] if pf else None)
rows = []
for nt, np_, kind, reps in ((64, 128, "full", 4), (96, 192, "full", 3), (64, 128, "factor", 6), (96, 192, "factor", 4)):
    ratio_cpu, pf_s, pf_a, med_s, med_a = [], [], [], [], []
    for _ in range(ROUNDS):
        a, fa = one(nt, np_, "arena", kind, reps); s, fs = one(nt, np_, "system", kind, reps)
        ca, cs = st.median(a["cpu_s"]), st.median(s["cpu_s"]); ratio_cpu.append(cs / ca); pf_s.append(fs); pf_a.append(fa); med_s.append(cs); med_a.append(ca)
    rows.append({"nt": nt, "kind": kind, "rounds": ROUNDS, "cpu_ratio_system_over_arena_median": st.median(ratio_cpu), "iqr": [sorted(ratio_cpu)[len(ratio_cpu) // 4], sorted(ratio_cpu)[3 * len(ratio_cpu) // 4]], "min_max": [min(ratio_cpu), max(ratio_cpu)], "median_cpu_system": st.median(med_s), "median_cpu_arena": st.median(med_a), "page_faults_system_process": st.median(pf_s), "page_faults_arena_process": st.median(pf_a), "load1": os.getloadavg()[0]})
    print(rows[-1], flush=True); json.dump(rows, open(OUT, "w"), indent=1)
