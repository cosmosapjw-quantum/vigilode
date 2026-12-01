"""E4 analysis: cost versus achieved error on the UC-S1 sphere. Ratios are only formed where achieved-error ranges overlap (log-log interpolation), and are exploratory."""
import json, sys, numpy as np
rows = json.load(open(sys.argv[1]))["rows"]; out = {"rows": [], "matched_error": {}}
def med(v): return float(np.median(v)) if v else None
d = {}
for r in rows:
    if r.get("E") is None: continue
    key = (r["nt"], r["arm"]); d.setdefault(key, []).append((r["rtol"], r["E"], med(r["cpu_s"]), med(r["wall_s"]), r["instructions_u_per_run"], r["accepted"], r.get("rejected"), r.get("lin_fail")))
for k in d: d[k].sort(key=lambda x: -x[0])
table = {f"{k[0]}_{k[1]}": [dict(zip(("rtol", "E", "cpu_s", "wall_s", "instructions", "accepted", "rejected", "lin_fail"), x)) for x in v] for k, v in d.items()}
out["table"] = table
def interp_cost(points, target, idx):
    """log-log interpolation of cost at achieved error = target; None outside the arm's own error range"""
    E = np.array([p[1] for p in points]); c = np.array([p[idx] for p in points], dtype=float)
    o = np.argsort(E); E, c = E[o], c[o]
    if target < E[0] or target > E[-1]: return None
    return float(np.exp(np.interp(np.log(target), np.log(E), np.log(c))))
for nt in (64, 96):
    res = {}
    for tgt in (1e-6, 1e-7, 1e-8, 1e-9):
        row = {}
        for arm in ("sparse", "p2sep", "banded"):
            if (nt, arm) not in d: continue
            cpu = interp_cost(d[(nt, arm)], tgt, 2); ins = interp_cost(d[(nt, arm)], tgt, 4)
            row[arm] = {"cpu_s": cpu, "instructions": ins}
        if row.get("sparse", {}).get("cpu_s") and row.get("banded", {}).get("cpu_s"):
            row["banded_over_sparse_instructions"] = row["banded"]["instructions"] / row["sparse"]["instructions"]
            row["banded_over_sparse_cpu_s"] = row["banded"]["cpu_s"] / row["sparse"]["cpu_s"]
        if row.get("p2sep", {}).get("instructions") and row.get("sparse", {}).get("instructions"):
            row["p2sep_over_sparse_instructions"] = row["p2sep"]["instructions"] / row["sparse"]["instructions"]
            row["p2sep_over_sparse_cpu_s"] = row["p2sep"]["cpu_s"] / row["sparse"]["cpu_s"]
        res[f"E={tgt:g}"] = row
    out["matched_error"][f"{nt}x{2*nt}"] = res
# matrix-free default arm (one over-solved point): equal achieved error, and equal target (rtol 1e-6), reported separately
m = d[(64, "mf")][0]; E_mf, cpu_mf, ins_mf = m[1], m[2], m[4]
s_cpu, s_ins = interp_cost(d[(64, "sparse")], E_mf, 2), interp_cost(d[(64, "sparse")], E_mf, 4)
s6 = next(x for x in d[(64, "sparse")] if x[0] == 1e-6)
out["matrix_free_64x128"] = {"mf": {"rtol": 1e-6, "E": E_mf, "cpu_s": cpu_mf, "instructions": ins_mf, "accepted": m[5], "rejected": m[6], "lin_fail": m[7]},
    "equal_achieved_error": {"E": E_mf, "sparse_cpu_s_interpolated": s_cpu, "sparse_instructions_interpolated": s_ins, "mf_over_sparse_cpu_s": cpu_mf / s_cpu, "mf_over_sparse_instructions": ins_mf / s_ins},
    "equal_request_rtol_1e-6_(errors differ)": {"sparse_E": s6[1], "mf_E": E_mf, "mf_over_sparse_cpu_s": cpu_mf / s6[2], "mf_over_sparse_instructions": ins_mf / s6[4]},
    "note": "single matrix-free point; user-mode instruction counts include process start-up; CPU time measured at 1-minute load 46 to 107"}
json.dump(out, open(sys.argv[2], "w"), indent=1)
for nt in (64, 96):
    for arm in ("sparse", "p2sep", "banded"):
        if (nt, arm) in d: print(nt, arm, [(f"{x[0]:.0e}", f"{x[1]:.1e}", f"{x[4]:.2e}" if x[4] else None) for x in d[(nt, arm)]])
for k, v in out["matched_error"].items():
    print(k); [print('  ', kk, {a: (round(b, 3) if isinstance(b, float) else (None if b is None else {c: ('%.3g' % e if e else None) for c, e in b.items()})) for a, b in vv.items()}) for kk, vv in v.items()]
