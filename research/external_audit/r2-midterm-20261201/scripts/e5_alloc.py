"""E5: cost of heap allocation in the sparse direct route (System allocator vs a pre-touched bump arena). Uses user-mode instruction counts (perf) as the load-insensitive measure; CPU time also recorded."""
import json, os, subprocess as S, sys
BIN, OUT = sys.argv[1], sys.argv[2]; CORE = sys.argv[3] if len(sys.argv) > 3 else "9"
def one(nt, np_, rtol, mode, kind, reps):
    cmd = ["taskset", "-c", CORE, BIN, str(nt), str(np_), str(rtol), mode, str(reps), kind]
    p = S.run(["perf", "stat", "-e", "instructions:u,cycles:u", "-x", ",", "-o", "/dev/stderr"] + cmd, capture_output=True, text=True, timeout=1500)
    ins = [float(l.split(",")[0]) for l in p.stderr.splitlines() if "instructions" in l and l.split(",")[0].replace(".", "").isdigit()]
    cyc = [float(l.split(",")[0]) for l in p.stderr.splitlines() if "cycles" in l and l.split(",")[0].replace(".", "").isdigit()]
    if p.returncode != 0 or not p.stdout.strip(): print("FAILED", nt, np_, mode, kind, reps, p.returncode, p.stderr[-400:]); raise SystemExit(1)
    return json.loads(p.stdout.strip().splitlines()[-1]), (ins[0] if ins else None), (cyc[0] if cyc else None)
rows = []
for nt, np_ in ((64, 128), (96, 192)):
    for kind in ("factor", "full"):
        R = (4, 8) if kind == "full" else (6, 12)
        for mode in ("system", "arena"):
            r1 = one(nt, np_, 1e-6, mode, kind, R[0]); r2 = one(nt, np_, 1e-6, mode, kind, R[1])
            dI = (r2[1] - r1[1]) / (R[1] - R[0]) if r1[1] and r2[1] else None; dC = (r2[2] - r1[2]) / (R[1] - R[0]) if r1[2] and r2[2] else None
            row = {"nt": nt, "np": np_, "kind": kind, "mode": mode, "R": R, "instr_per_run": dI, "cycles_per_run": dC, "cpu_s_median": sorted(r2[0]["cpu_s"])[len(r2[0]["cpu_s"]) // 2], "alloc_stats_(alloc,dealloc,realloc,bytes,peak)": r2[0]["alloc_dealloc_realloc_bytes_peak"], "cpu_s": r2[0]["cpu_s"], "load1": os.getloadavg()[0]}
            rows.append(row); print({k: row[k] for k in ("nt", "kind", "mode", "instr_per_run", "cycles_per_run", "cpu_s_median", "alloc_stats_(alloc,dealloc,realloc,bytes,peak)")}, flush=True)
            json.dump(rows, open(OUT, "w"), indent=1)
