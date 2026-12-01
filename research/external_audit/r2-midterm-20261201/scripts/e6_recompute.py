"""E6: recompute N02/N03/N05 timing decisions from the raw stdout with an independent implementation (own parser, own bootstrap).
Exploratory counterfactual: each node's frozen rule with ONLY the allocation clause removed."""
import json, hashlib, sys, numpy as np
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
R = AUDIT_ROOT + "/research/vigilode_r2"
SEED = 20261201; B = 10000
def sha(p): return hashlib.sha256(open(p, 'rb').read()).hexdigest()
def rows(f, tag):
    out = []; dec = json.JSONDecoder()
    for line in open(f):
        i = line.find(tag + ' {')
        if i >= 0: out.append(dec.raw_decode(line[i + len(tag) + 1:])[0])
    return out
def ratios(tr, ref, cand): return [[b[ref] / b[cand] for b in r['time_ns']] for r in tr]
def boot(mat, seed=SEED, n=B):
    """hierarchical: resample blocks within each case, then cases; median of case medians"""
    rng = np.random.default_rng(seed); M = np.array(mat); K, N = M.shape; res = np.empty(n)
    med = np.median(M, axis=1)
    for b in range(n):
        idx = rng.integers(0, N, (K, N)); m = np.median(np.take_along_axis(M, idx, 1), axis=1)
        res[b] = np.median(m[rng.integers(0, K, K)])
    return float(np.median(med)), float(np.quantile(res, .025)), float(np.quantile(res, .975)), [float(x) for x in med]
out = {"inputs": {}, "seed": SEED, "resamples": B}
def fallback(row_endpoints):
    return None
# ---------------- N02
f = f"{R}/R2-N02/final01/r2_workspace_pilot.stdout"; out["inputs"]["N02"] = sha(f); t2 = rows(f, "R2_TRAIN")
res = {}
for name, (a, b) in {"native/reuse": (0, 2), "legacy/reuse": (1, 2), "native/legacy": (0, 1)}.items(): res[name] = boot(ratios(t2, a, b))
out["N02"] = {"rows": [(r['id'], r['tol']) for r in t2], "results": {k: {"median": v[0], "lo95": v[1], "hi95": v[2], "case_medians": v[3]} for k, v in res.items()},
              "counterfactual_allocation_clause_removed": {"remaining_rule": "lower95 speedup vs native >= 1.15", "lower95": res["native/reuse"][1], "verdict_unchanged": bool(res["native/reuse"][1] < 1.15)},
              "amdahl_check": json.load(open(f"{R}/R2-N01/FINDINGS.json"))["ideal_speedup_if_target_guard_removed"]}
# ---------------- N03 (arms: 0 native, 1 N02 workspace, 2 A, 3 B)
f = f"{R}/R2-N03/final01/r2_affine_pilot.stdout"; out["inputs"]["N03"] = sha(f); t3 = rows(f, "R3_TRAIN")
def structure(r):
    """Structural class read from the stored problem data (not from the outcome): upper-bidiagonal affine (P1..P8) or other."""
    m = np.array(r['matrix']); n = len(r['initial']); sub = m[:n, :n]
    strictly_lower = np.abs(np.tril(sub, -1)).max() if n > 1 else 0.0
    above = np.abs(np.triu(sub, 2)).max() if n > 2 else 0.0
    return {"id": r['id'], "n": n, "upper_bidiagonal_linear_part": bool(strictly_lower == 0 and above == 0), "pilot_id_le_8": r['id'] <= 8}
cls = {r['id']: structure(r) for r in t3}
out["N03"] = {"structure": cls, "cases": {}}
for name, (a, b) in {"native/A": (0, 2), "native/B": (0, 3), "N02/A": (1, 2), "N02/B": (1, 3)}.items():
    m = ratios(t3, a, b); e = boot(m); aff = [i for i, r in enumerate(t3) if r['id'] <= 8]; non = [i for i, r in enumerate(t3) if r['id'] > 8]
    out["N03"]["cases"][name] = {"all12": {"median": e[0], "lo95": e[1], "hi95": e[2]}, "case_medians": {f"P{r['id']}@{r['tol']}": x for r, x in zip(t3, e[3])},
        "affine_rows_only(exploratory)": dict(zip(("median", "lo95", "hi95"), boot([m[i] for i in aff])[:3])),
        "nonaffine_rows_only(exploratory)": dict(zip(("median", "lo95", "hi95"), boot([m[i] for i in non])[:3]))}
# pooled fallback counts as the node recorded them
abl = json.load(open(f"{R}/R2-N03/ABLATION.json"))
tot_att = {i: sum(c['attempts'][i] for c in abl['cases']) for i in range(4)}; tot_fb = {i: sum(c['fallback'][i] for c in abl['cases']) for i in range(4)}
affids = [c for c in abl['cases'] if c['id'] <= 8]
out["N03"]["pooled_fallback"] = {"A(index2)": [tot_fb[2], tot_att[2]], "B(index3)": [tot_fb[3], tot_att[3]], "affine_rows_B": [sum(c['fallback'][3] for c in affids), sum(c['attempts'][3] for c in affids)]}
out["N03"]["counterfactual_allocation_clause_removed"] = {"remaining_rules": ["lower95 speedup vs native >= 1.15", "fallback fraction <= 0.1"], "lower95_B": out["N03"]["cases"]["native/B"]["all12"]["lo95"], "fallback_B": tot_fb[3] / tot_att[3], "verdict_unchanged": bool(out["N03"]["cases"]["native/B"]["all12"]["lo95"] < 1.15 or tot_fb[3] / tot_att[3] > .1)}
# ---------------- N05 (arms 0 sparse-old 1 sparse-six 2 p2-separable; 5 repeats, 4 rows)
f = f"{R}/R2-N05/final01/r2_sphere_crossover.stdout"; out["inputs"]["N05"] = sha(f); t5 = rows(f, "R5_TRAIN")
res5 = {}
for name, (a, b) in {"old/six": (0, 1), "p2/old": (2, 0), "p2/six": (2, 1)}.items(): res5[name] = boot(ratios(t5, a, b))
tr = json.load(open(f"{R}/R2-N05/TRAINING_RESULTS.json"))
out["N05"] = {"rows": [(r.get('nt'), r.get('np'), r.get('rtol')) for r in t5], "results": {k: {"median": v[0], "lo95": v[1], "hi95": v[2], "case_medians": v[3]} for k, v in res5.items()},
              "node_selection_inputs": {"allocation_refinement_no_regress": tr["allocation_refinement_no_regress"], "selected": tr["selected_training_candidate"]},
              "counterfactual_allocation_clause_removed": {"remaining_rules": ["all four matched vs old", "median paired ratio old/six >= 1.0", "p2 rule passes"],
                 "matched_old_six": all(c['matches']['0_1']['matched'] for c in tr['cases']), "old/six_median": res5["old/six"][0], "would_select_six": bool(all(c['matches']['0_1']['matched'] for c in tr['cases']) and res5["old/six"][0] >= 1.0)}}
# allocation deltas per row old->six
out["N05"]["alloc_old_six"] = [{"row": (c['nt'], c['np'], c['rtol']), "peak_old": c['allocations'][0]['peak_live_delta_bytes'], "peak_six": c['allocations'][1]['peak_live_delta_bytes'], "requested_old": c['allocations'][0]['requested_bytes'], "requested_six": c['allocations'][1]['requested_bytes']} for c in tr['cases']]
json.dump(out, open(sys.argv[1], 'w'), indent=1)
for k in ("native/reuse", "legacy/reuse"): print('N02', k, [round(x, 4) for x in (out["N02"]["results"][k]["median"], out["N02"]["results"][k]["lo95"], out["N02"]["results"][k]["hi95"])])
for k in ("native/A", "native/B", "N02/B"):
    v = out["N03"]["cases"][k]; print('N03', k, {q: {kk: round(vv, 4) for kk, vv in v[q].items()} for q in ("all12", "affine_rows_only(exploratory)", "nonaffine_rows_only(exploratory)")})
print('N03 pooled fallback', out["N03"]["pooled_fallback"], out["N03"]["counterfactual_allocation_clause_removed"])
for k in ("old/six", "p2/old", "p2/six"): print('N05', k, [round(x, 4) for x in (res5[k][0], res5[k][1], res5[k][2])])
print('N05 counterfactual', out["N05"]["counterfactual_allocation_clause_removed"], out["N05"]["node_selection_inputs"])
print('N02 counterfactual', out["N02"]["counterfactual_allocation_clause_removed"], out["N02"]["amdahl_check"])
