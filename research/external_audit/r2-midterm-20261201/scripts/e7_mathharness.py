"""E7: offline recomputation of the R2 MathHarness bookkeeping. Reads stored events only; does not write or modify any weight file."""
import json, sys, collections, hashlib, glob
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
R = AUDIT_ROOT + "/research/vigilode_r2"
out = {"inputs": {}}
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
ev = []
for n in range(1, 7):
    p = f"{R}/R2-N0{n}/WEIGHT_EVENTS.jsonl"; out["inputs"][f"N0{n}"] = sha(p); ev += [json.loads(l) for l in open(p)]
out["event_count"] = len(ev); out["dispositions"] = dict(collections.Counter(e.get('disposition') for e in ev))
# (1) replay the final posterior from the stored before/after state: every Beta update is listed in MATHHARNESS_UPDATE.json / NODE evidence
final = json.load(open(f"{R}/POLICY_STATE.json"))["proposal_beta"]; init = json.load(open(f"{R}/POLICY_INITIAL.json"))["proposal_beta"]
out["posterior_final"] = {k: {"a": v["a"], "b": v["b"], "trials": v["qualified_trials"], "mean": round(v["mean"], 4)} for k, v in final.items()}
out["posterior_initial"] = {k: {"a": v["a"], "b": v["b"]} for k, v in init.items()}
out["beta_success_total"] = sum(v["a"] - 1 for v in final.values()); out["beta_failure_total"] = sum(v["b"] - 1 for v in final.values()); out["arms_with_any_trial"] = sum(v["qualified_trials"] > 0 for v in final.values())
# each Beta trial is one failure; class of failure text from the node records
fails = [(e['node'], e.get('reason'), e.get('applied_delta')) for e in ev if e.get('disposition') == 'NEGATIVE']
out["negative_events"] = [{"node": a, "reason": (b or '')[:160], "arm": (c or {}).get('arm')} for a, b, c in fails]
# (2) counterfactual with ONLY the allocation/memory clause removed from the success rule; the other frozen numbers are those recomputed in E6
e6 = json.load(open(sys.argv[2]))
out["counterfactual_no_allocation_clause"] = [
  {"trial": "N02 owned_workspace", "lower95_vs_native": e6["N02"]["results"]["native/reuse"]["lo95"], "required": 1.15, "still_failure": bool(e6["N02"]["results"]["native/reuse"]["lo95"] < 1.15)},
  {"trial": "N03 A cheap_screen_suffix", "lower95_vs_native": e6["N03"]["cases"]["native/A"]["all12"]["lo95"], "required": 1.15, "still_failure": bool(e6["N03"]["cases"]["native/A"]["all12"]["lo95"] < 1.15)},
  {"trial": "N03 B structured_current_target", "lower95_vs_native": e6["N03"]["cases"]["native/B"]["all12"]["lo95"], "required": 1.15, "still_failure": bool(e6["N03"]["cases"]["native/B"]["all12"]["lo95"] < 1.15)},
  {"trial": "N05 MOL_structured (six vs old)", "lower95_six_vs_old": e6["N05"]["results"]["old/six"]["lo95"], "required": 1.15, "still_failure": bool(e6["N05"]["results"]["old/six"]["lo95"] < 1.15)}]
out["allocation_clause_decided_any_beta_trial"] = any(not t["still_failure"] for t in out["counterfactual_no_allocation_clause"])
# (3) opportunity weight: effect of the 50/50 byte share (N01 certified group, per-phase medians from PROFILE_ANALYSIS.json)
pa = json.load(open(f"{R}/R2-N01/PROFILE_ANALYSIS.json"))["groups"]["certified"]
t = pa["median_normalized_time_diagnostic"]; rq = {k: v for k, v in pa["phase_requests_total"].items()}; by = pa["phase_bytes_total"]; S = sum(by.values())
tt = sum(t.values())
rows = {k: {"time_share": round(t[k] / tt, 4) if tt else 0, "byte_share": round(by[k] / S, 4)} for k in t}
rec = json.load(open(f"{R}/R2-N01/MATHHARNESS_WEIGHTS.json"))["opportunity"]["certified"]["observed"]
for k in rows: rows[k]["recorded_observed_q"] = round(rec[k], 4); rows[k]["time_only_rank"] = None
rank = sorted(rows, key=lambda k: -rows[k]["time_share"]); recrank = sorted(rows, key=lambda k: -rows[k]["recorded_observed_q"])
out["opportunity_certified"] = {"phases": rows, "top3_by_time": rank[:3], "top3_by_recorded_q": recrank[:3], "n01_recorded_ideal_speedup_if_target_and_guard_removed": json.load(open(f"{R}/R2-N01/FINDINGS.json"))["ideal_speedup_if_target_guard_removed"]}
# (4) measured vectors of the R2 trials (descriptive, no scalar score)
abl = json.load(open(f"{R}/R2-N03/ABLATION.json")); 
out["measured_vectors"] = {
  "N02_reuse_vs_native": {"time_ratio_native_over_reuse": [e6["N02"]["results"]["native/reuse"][k] for k in ("median", "lo95", "hi95")], "alloc_requests_warm_certified": "9320 -> 0 (400 calls)", "achieved_error_match": "12/12", "scope": "n<=8 certified path"},
  "N03_B_vs_native": {"time_ratio": [e6["N03"]["cases"]["native/B"]["all12"][k] for k in ("median", "lo95", "hi95")], "affine_rows_only": [e6["N03"]["cases"]["native/B"]["affine_rows_only(exploratory)"][k] for k in ("median", "lo95", "hi95")], "fallback_B_pooled": e6["N03"]["pooled_fallback"]["B(index3)"], "peak_note": "warm certified 0 alloc, 20 cells", "scope": "affine P1..P8 only"},
  "N05_old_vs_six": {"time_ratio": [e6["N05"]["results"]["old/six"][k] for k in ("median", "lo95", "hi95")], "jvp_ratio": 0.75, "peak_live_delta": [(r["peak_six"] - r["peak_old"]) for r in e6["N05"]["alloc_old_six"]]},
  "N05_sparse_vs_P2sep": {"time_ratio_p2_over_sparse": [e6["N05"]["results"]["p2/old"][k] for k in ("median", "lo95", "hi95")]}}
json.dump(out, open(sys.argv[1], 'w'), indent=1)
print(out["event_count"], out["dispositions"], "success/failure", out["beta_success_total"], out["beta_failure_total"])
for t_ in out["counterfactual_no_allocation_clause"]: print(t_)
print("allocation clause decided any Beta trial:", out["allocation_clause_decided_any_beta_trial"]); print("opportunity top by time:", rank[:3], "top by recorded q:", recrank[:3])
