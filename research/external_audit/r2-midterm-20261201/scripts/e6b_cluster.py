"""E6b (added after seeing E6): how much the small-sample design limits the N02/N03/N05 intervals.
The frozen bootstrap resamples rows (problem x tolerance). The two tolerances of one problem are not independent, so here problems are resampled instead,
and the median is also recomputed with each problem left out. Descriptive; no verdict is changed by this file.
Usage: e6b_cluster.py <out json>"""
import json, sys, numpy as np
sys.argv_out = sys.argv[1]
src = open(__file__.replace("e6b_cluster", "e6_recompute")).read().split("out = {")[0]
ns = {"__file__": __file__.replace("e6b_cluster", "e6_recompute")}; exec(src, ns); R, rows, ratios = ns["R"], ns["rows"], ns["ratios"]
SEED, B = 20261201, 10000
def analyse(tr, a, b, keep=lambda r: True, key=lambda r: r["id"]):
    sel = [(r, m) for r, m in zip(tr, ratios(tr, a, b)) if keep(r)]
    groups = {}
    for r, m in sel: groups.setdefault(key(r), []).append(np.array(m))
    names = sorted(groups, key=str); rng = np.random.default_rng(SEED)
    case_med = {k: [float(np.median(m)) for m in v] for k, v in groups.items()}
    stat = lambda ks: float(np.median([x for k in ks for x in case_med[k]]))
    res = np.empty(B)
    for t in range(B):
        pick = rng.integers(0, len(names), len(names)); vals = []
        for i in pick:
            for m in groups[names[i]]: vals.append(np.median(m[rng.integers(0, len(m), len(m))]))
        res[t] = np.median(vals)
    loo = {str(k): stat([q for q in names if q != k]) for k in names} if len(names) > 1 else {}
    return {"problems": len(names), "rows": len(sel), "median_of_row_medians": stat(names), "cluster_bootstrap_95": [float(np.quantile(res, .025)), float(np.quantile(res, .975))],
            "leave_one_problem_out_median_range": [min(loo.values()), max(loo.values())] if loo else None, "leave_one_problem_out": loo,
            "row_medians": {str(k): v for k, v in case_med.items()}}
t2 = rows(f"{R}/R2-N02/final01/r2_workspace_pilot.stdout", "R2_TRAIN"); t3 = rows(f"{R}/R2-N03/final01/r2_affine_pilot.stdout", "R3_TRAIN"); t5 = rows(f"{R}/R2-N05/final01/r2_sphere_crossover.stdout", "R5_TRAIN")
aff = lambda r: r["id"] <= 8
out = {"N02 native/reuse": analyse(t2, 0, 2), "N02 legacy/reuse": analyse(t2, 1, 2), "N03 native/B all": analyse(t3, 0, 3), "N03 native/B affine rows": analyse(t3, 0, 3, aff),
       "N03 N02-route/B all": analyse(t3, 1, 3), "N03 N02-route/B affine rows": analyse(t3, 1, 3, aff),
       "N05 old/six": analyse(t5, 0, 1, key=lambda r: (r["nt"], r["np"])), "N05 p2/old": analyse(t5, 2, 0, key=lambda r: (r["nt"], r["np"]))}
out["absolute_call_time_ns_median(native arm)"] = {"N02": [float(np.median([b[0] for b in r["time_ns"]])) for r in t2], "N03": [float(np.median([b[0] for b in r["time_ns"]])) for r in t3]}
json.dump(out, open(sys.argv_out, "w"), indent=1)
for k, v in out.items():
    if isinstance(v, dict) and "problems" in v: print(k, v["problems"], "problems", round(v["median_of_row_medians"], 4), [round(x, 4) for x in v["cluster_bootstrap_95"]], "LOO", [round(x, 4) for x in v["leave_one_problem_out_median_range"]])
print({k: [round(x) for x in v] for k, v in out["absolute_call_time_ns_median(native arm)"].items()})
