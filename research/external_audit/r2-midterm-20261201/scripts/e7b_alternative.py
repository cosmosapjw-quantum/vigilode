"""E7b (added after E7): what the stored R2 measurements would say under a reward that keeps effect size, uncertainty and a vector of costs.
Offline; reads stored node results and the audit's E6/E6B/E7 files only. POLICY_STATE.json and WEIGHT_EVENTS.jsonl are neither read nor written here.
Usage: e7b_alternative.py <evidence dir> <out json>"""
import json, math, sys, numpy as np
from statistics import NormalDist
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
EV, OUT = sys.argv[1:3]; R = AUDIT_ROOT + "/research/vigilode_r2"
E6B = json.load(open(f"{EV}/e6/E6B_cluster.json")); E7 = json.load(open(f"{EV}/e7/E7.json"))
abl = json.load(open(f"{R}/R2-N03/ABLATION.json")); n05 = json.load(open(f"{R}/R2-N05/TRAINING_RESULTS.json"))
out = {"prior": "log speedup ~ Normal(0, 0.5^2): centred on no change, about a factor 1.6 either way; chosen before the numbers below were computed, not tuned"}
# 1. opportunity by time share with the Amdahl bound of removing a phase completely
ph = E7["opportunity_certified"]["phases"]
out["opportunity_by_time"] = sorted([{"phase": k, "time_share": v["time_share"], "amdahl_bound_if_removed": round(1 / (1 - v["time_share"]), 4), "can_reach_1.15": 1 / (1 - v["time_share"]) >= 1.15, "recorded_q": v["recorded_observed_q"]} for k, v in ph.items()], key=lambda r: -r["time_share"])
out["opportunity_rank_of_top_recorded_q_by_time"] = 1 + [r["phase"] for r in out["opportunity_by_time"]].index(max(ph, key=lambda k: ph[k]["recorded_observed_q"]))
# 2. effect-size posterior per implementation (problem-level cluster bootstrap as the likelihood width)
def post(name, d, scope):
    m = math.log(d["median_of_row_medians"]); lo, hi = [math.log(x) for x in d["cluster_bootstrap_95"]]; se = max((hi - lo) / (2 * 1.959964), 1e-3); p0 = 0.5
    w = 1 / (1 / p0 ** 2 + 1 / se ** 2); mu = w * m / se ** 2; sd = math.sqrt(w); N = NormalDist(mu, sd)
    return {"implementation": name, "scope": scope, "problems": d["problems"], "rows": d["rows"], "measured_median": d["median_of_row_medians"], "cluster_95": d["cluster_bootstrap_95"], "posterior_median_speedup": math.exp(mu), "posterior_95": [math.exp(mu - 1.96 * sd), math.exp(mu + 1.96 * sd)], "P(speedup>1)": 1 - N.cdf(0.0), "P(speedup>=1.15)": 1 - N.cdf(math.log(1.15))}
out["effect_size_posteriors"] = [post("N02 workspace reuse vs its own predecessor (legacy certified)", E6B["N02 legacy/reuse"], "certified route, n<=8"), post("N02 workspace reuse vs native", E6B["N02 native/reuse"], "same"),
    post("N03 B prepared direct vs native", E6B["N03 native/B all"], "12 rows, 6 problems"), post("N03 B prepared direct vs native, affine problems", E6B["N03 native/B affine rows"], "8 rows, 4 problems (class readable from the stored matrix before any run)"),
    post("N03 B prepared direct vs N02 route", E6B["N03 N02-route/B all"], "12 rows, 6 problems"), post("N05 six-colour vs greedy", E6B["N05 old/six"], "2 grids"), post("N05 sparse direct vs P2-separable", E6B["N05 p2/old"], "2 grids")]
# 3. cost vectors and Pareto relation
def tot(i, key): return sum(c["allocations"][i][key] for c in abl["cases"])
fb = lambda i: (sum(c["fallback"][i] for c in abl["cases"]), sum(c["attempts"][i] for c in abl["cases"]))
def rel(v, time_ci, extra_worse=(), tol=0.02):
    """v: dict dim -> candidate/reference ratio where smaller is better; a difference within 2 percent counts as equal; a time difference counts only if its cluster interval excludes 1"""
    better = [k for k, x in v.items() if k != "time" and x < 1 - tol]; worse = [k for k, x in v.items() if k != "time" and x > 1 + tol] + list(extra_worse); uncertain = []
    lo, hi = time_ci
    if lo > 1 + tol: better.append("time")
    elif hi < 1 - tol: worse.append("time")
    elif not (1 - tol <= lo and hi <= 1 + tol): uncertain.append("time")
    return {"better": better, "worse": worse, "uncertain": uncertain, "relation": "dominates" if better and not worse else ("dominated" if worse and not better else ("trade-off" if better and worse else "equal"))}
vec = {}; ci = {}; ew = {}
vec["N02 reuse vs legacy certified"] = {"time": 1 / E6B["N02 legacy/reuse"]["median_of_row_medians"], "warm_alloc_requests(9320->0)": 0.0, "error": 1.0}
vec["N03 B vs N02 route"] = {"time": 1 / E6B["N03 N02-route/B all"]["median_of_row_medians"], "full_call_alloc_count": tot(3, "alloc") / tot(1, "alloc"), "full_call_alloc_bytes": tot(3, "bytes") / tot(1, "bytes"), "fallback_share": (fb(3)[0] / fb(3)[1]) / (fb(1)[0] / fb(1)[1]), "error": 1.0}
vec["N03 B vs native"] = {"time": 1 / E6B["N03 native/B all"]["median_of_row_medians"], "full_call_alloc_count": tot(3, "alloc") / tot(0, "alloc"), "full_call_alloc_bytes": tot(3, "bytes") / tot(0, "bytes"), "error": 1.0}
six = lambda k: float(np.median([c["allocations"][1][k] / c["allocations"][0][k] for c in n05["cases"]])); sp = lambda k: float(np.median([c["allocations"][0][k] / c["allocations"][2][k] for c in n05["cases"]]))
vec["N05 six-colour vs greedy"] = {"time": 1 / E6B["N05 old/six"]["median_of_row_medians"], "jvp": 0.75, "peak_bytes": six("peak_live_delta_bytes"), "requested_bytes": six("requested_bytes"), "alloc_count": six("alloc"), "error": 1.0}
vec["N05 sparse direct vs P2-separable"] = {"time": 1 / E6B["N05 p2/old"]["median_of_row_medians"], "peak_bytes": sp("peak_live_delta_bytes"), "requested_bytes": sp("requested_bytes"), "alloc_count": sp("alloc"), "error": float(np.median([c["errors"][0] / c["errors"][2] for c in n05["cases"]]))}
ci = {"N02 reuse vs legacy certified": "N02 legacy/reuse", "N03 B vs N02 route": "N03 N02-route/B all", "N03 B vs native": "N03 native/B all", "N05 six-colour vs greedy": "N05 old/six", "N05 sparse direct vs P2-separable": "N05 p2/old"}
ew = {"N03 B vs native": ["fallback share 100/256 against 0"]}
out["cost_vectors_candidate_over_reference_(smaller_is_better)"] = {k: {"vector": v, "time_speedup_cluster_95": E6B[ci[k]]["cluster_bootstrap_95"], **rel(v, E6B[ci[k]]["cluster_bootstrap_95"], ew.get(k, ()))} for k, v in vec.items()}
out["pooled_fallback_(native,N02,A,B)"] = [list(fb(i)) for i in range(4)]
json.dump(out, open(OUT, "w"), indent=1)
for r in out["effect_size_posteriors"]: print(r["implementation"], "| measured", round(r["measured_median"], 3), [round(x, 3) for x in r["cluster_95"]], "| post", round(r["posterior_median_speedup"], 3), [round(x, 3) for x in r["posterior_95"]], "P>1", round(r["P(speedup>1)"], 3), "P>=1.15", round(r["P(speedup>=1.15)"], 3))
for k, v in out["cost_vectors_candidate_over_reference_(smaller_is_better)"].items(): print(k, v["relation"], "better", v["better"], "worse", v["worse"], "uncertain", v["uncertain"], {q: round(x, 4) for q, x in v["vector"].items()})
for r in out["opportunity_by_time"][:6]: print(r)
print("rank by time of the phase ranked first by recorded q:", out["opportunity_rank_of_top_recorded_q_by_time"], "fallback", out["pooled_fallback_(native,N02,A,B)"])
