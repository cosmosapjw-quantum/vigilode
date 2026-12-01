"""E4L analysis: low-load CPU time and instruction counts versus achieved error (UC-S1 sphere). Only rows with 1-minute load <= 8 at both ends are used.
Costs at an equal achieved error come from log-log interpolation inside each arm's own error range, per round, then median and range over rounds.
Usage: e4l_analysis.py <E4L_rows.json> <E4_rows.json> <out json>"""
import json, sys, numpy as np
L = json.load(open(sys.argv[1])); rows = [r for r in L["rows"] if r.get("eligible") and r.get("E") is not None]
first = {(r["nt"], r["arm"], r["rtol"]): r for r in json.load(open(sys.argv[2]))["rows"] if r.get("E") is not None}
out = {"rows_total": len(L["rows"]), "rows_eligible": len(rows), "load1_range": [min(min(r["load1_before"], r["load1_after"]) for r in L["rows"]), max(max(r["load1_before"], r["load1_after"]) for r in L["rows"])], "binaries": L["binaries"], "core": L["core"], "bitwise": {}, "table": {}, "matched_error": {}}
# 1. determinism: every repetition of a (grid, arm, rtol) gives the same end state, equal to the first campaign's
same_rounds = same_first = compared = 0; seen = {}
for r in rows:
    if r["arm"] == "cvode_klu": continue
    k = (r["nt"], r["arm"], r["rtol"]); seen.setdefault(k, set()).add(r["dump_sha256"])
same_rounds = all(len(v) == 1 for v in seen.values())
for k, v in seen.items():
    if k in first and first[k].get("dump_sha256"): compared += 1; same_first += (v == {first[k]["dump_sha256"]})
out["bitwise"] = {"arm_points": len(seen), "identical_over_rounds": bool(same_rounds), "compared_with_first_campaign": compared, "identical_to_first_campaign": same_first}
# 2. table
med = lambda v: float(np.median(v))
tab = {}
for r in rows: tab.setdefault((r["nt"], r["arm"], r["rtol"]), []).append(r)
for (nt, arm, rt), v in sorted(tab.items(), key=lambda x: (x[0][0], x[0][1], -x[0][2])):
    cpu = [med(r["cpu_s"]) for r in v]
    out["table"].setdefault(f"{nt}_{arm}", []).append({"rtol": rt, "E": v[0]["E"], "rounds": len(v), "cpu_s_median": med(cpu), "cpu_s_range": [min(cpu), max(cpu)], "instructions_median": med([r["instructions_u_per_run"] for r in v if r["instructions_u_per_run"]]), "accepted": v[0].get("accepted"), "rejected": v[0].get("rejected"), "lin_fail": v[0].get("lin_fail"), "cvode_steps": v[0].get("steps")})
# 3. ratios at equal achieved error
def curve(nt, arm, rnd, what):
    pts = []
    for (n, a, rt), v in tab.items():
        if n != nt or a != arm: continue
        for r in v:
            if r["round"] == rnd: pts.append((r["E"], med(r["cpu_s"]) if what == "cpu" else r["instructions_u_per_run"]))
    pts.sort(); return pts
def interp(pts, E):
    if len(pts) < 2 or not (pts[0][0] <= E <= pts[-1][0]): return None
    x, y = np.log([p[0] for p in pts]), np.log([p[1] for p in pts]); return float(np.exp(np.interp(np.log(E), x, y)))
def ratio(nt, num, den, E, what):
    v = []
    for rnd in range(5):
        a, b = interp(curve(nt, num, rnd, what), E), interp(curve(nt, den, rnd, what), E)
        if a and b: v.append(a / b)
    return {"rounds": len(v), "median": med(v), "range": [min(v), max(v)]} if v else None
for nt in (64, 96):
    res = {}
    for E in (1e-6, 1e-7, 3e-8, 1e-8, 1e-9, 1e-10):
        d = {}
        for num in ("p2sep", "banded", "cvode_klu"):
            for what in ("cpu", "instr"):
                q = ratio(nt, num, "sparse", E, what)
                if q: d[f"{num}_over_sparse_{what}"] = q
        if d: res[f"E={E:g}"] = d
    out["matched_error"][f"{nt}x{2 * nt}"] = res
m = [r for r in rows if r["arm"] == "mf"]
if m:
    m = m[0]; E = m["E"]; sp = lambda w: [interp(curve(64, "sparse", k, w), E) for k in range(5)]
    c, i = [x for x in sp("cpu") if x], [x for x in sp("instr") if x]
    s6 = [r for r in tab[(64, "sparse", 1e-6)]]
    out["matrix_free_64x128"] = {"E": E, "cpu_s": med(m["cpu_s"]), "instructions": m["instructions_u_per_run"], "accepted": m["accepted"], "rejected": m["rejected"], "lin_fail": m["lin_fail"], "load1": [m["load1_before"], m["load1_after"]],
        "equal_achieved_error": {"mf_over_sparse_cpu": med(m["cpu_s"]) / med(c) if c else None, "mf_over_sparse_instructions": m["instructions_u_per_run"] / med(i) if i else None},
        "equal_request_rtol_1e-6_errors_differ": {"sparse_E": s6[0]["E"], "mf_over_sparse_cpu": med(m["cpu_s"]) / med([med(r["cpu_s"]) for r in s6]), "mf_over_sparse_instructions": m["instructions_u_per_run"] / med([r["instructions_u_per_run"] for r in s6])}}
json.dump(out, open(sys.argv[3], "w"), indent=1)
print({k: out[k] for k in ("rows_total", "rows_eligible", "load1_range", "bitwise")})
for g, res in out["matched_error"].items():
    for E, d in res.items(): print(g, E, {k: (round(v["median"], 3), [round(x, 3) for x in v["range"]]) for k, v in d.items()})
print(out.get("matrix_free_64x128"))
