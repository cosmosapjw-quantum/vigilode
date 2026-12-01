"""E2/E3: reference quality and achieved errors of the endpoints stored by N06 (campaign01) against independently integrated references.
Usage: e3_errors.py <scratch_e2_dir> <out_dir>. No classification of N06 is changed."""
import json, os, sys, hashlib, numpy as np
import os as _os; AUDIT_ROOT = _os.environ.get("AUDIT_REPO_ROOT") or _os.path.abspath(_os.path.join(_os.path.dirname(_os.path.abspath(__file__)), "../../../.."))
D, OUT = sys.argv[1], sys.argv[2]; R2 = AUDIT_ROOT + "/research/vigilode_r2/R2-N06/campaign01/"
def w(a, b): return float(np.max(np.abs(a - b) / (.001 + np.abs(b))))
res = {"reference": {}, "achieved_error": {}}
refs = {}
for nt, np_ in ((64, 128), (96, 192)):
    cv = {r: np.fromfile(f"{D}/cv_{nt}_{r}.bin") for r in ("1e-9", "1e-10", "1e-11", "1e-12", "1e-13") if os.path.exists(f"{D}/cv_{nt}_{r}.bin") and os.path.getsize(f"{D}/cv_{nt}_{r}.bin") > 0}
    rd = {r: np.load(f"{D}/rd_{nt}_{r}.npy") for r in ("1e-9", "1e-10", "1e-11", "1e-12") if os.path.exists(f"{D}/rd_{nt}_{r}.npy")}
    best_cv = cv["1e-13"]; best_rd = rd[min(rd, key=float)]          # tightest
    d = w(best_cv, best_rd); dr = w(best_rd, best_cv)
    res["reference"][f"{nt}x{np_}"] = {"cvode_tolerances_vs_tightest_cvode": {r: w(cv[r], best_cv) for r in cv if r != "1e-13"}, "radau_tightest": min(rd, key=float), "radau_vs_cvode1e-13_weighted": w(best_rd, best_cv), "cross_method_disagreement_d": max(d, dr)}
    refs[nt] = (best_cv, best_rd, max(d, dr))
# --- achieved errors (reference = CVODE 1e-13; d = cross-method disagreement at tightest pair)
rows = {}; TARGET = {"1e-04": 1e-4, "1e-06": 1e-6}
def E(path, ref): return w(np.array(json.load(open(path))["result"]["endpoint"]), ref)
for nt in (64, 96):
    ref, _, d = refs[nt]
    for tag, t in TARGET.items():
        for arm in ("candidate", "RC2", "P1"):
            p = f"{R2}cal_{arm}_{nt}_{tag}.stdout"
            if os.path.getsize(p) == 0: rows[f"{arm}_{nt}_{tag}"] = {"returned": False}; continue
            x = json.load(open(p)); e = E(p, ref); rows[f"{arm}_{nt}_{tag}"] = {"returned": True, "E": e, "band": [max(0.0, e - d), e + d], "target": t, "meets_target": bool(e + d <= t), "wall_s_recorded": x["wall_ns"] / 1e9, "accepted": x["result"]["accepted"], "rejected": x["result"]["rejected"]}
res["achieved_error"] = rows
# --- rule A (N06 match), rule B (Pareto, post-hoc), rule C (target attainment, post-hoc) for each returned comparator row
cmp = {}
for nt in (64, 96):
    d = refs[nt][2]
    for tag, t in TARGET.items():
        c = rows[f"candidate_{nt}_{tag}"]
        for arm in ("RC2", "P1"):
            b = rows[f"{arm}_{nt}_{tag}"]
            if not b["returned"]: cmp[f"candidate_vs_{arm}_{nt}_{tag}"] = {"comparator_returned": False, "A": "UNMATCHED (comparator unavailable)", "B": "not evaluable", "C": "candidate meets target" if c["meets_target"] else "candidate misses target"}; continue
            lb, ub = b["band"]; lc, uc = c["band"]
            q = [lc / ub, uc / lb] if lb > 0 else None
            A = bool(q and q[0] >= .8 and q[1] <= 1.25 and max(uc, ub) <= t and d <= t / 100)
            speed = b["wall_s_recorded"] / c["wall_s_recorded"]
            cmp[f"candidate_vs_{arm}_{nt}_{tag}"] = {"comparator_returned": True, "E_candidate": c["E"], "E_comparator": b["E"], "error_ratio_band": q, "A_N06_match": A, "B_pareto": {"candidate_more_accurate": bool(uc <= lb), "comparator_more_accurate": bool(ub <= lc), "candidate_faster_recorded": bool(speed > 1), "verdict": ("candidate dominates" if uc <= lb and speed > 1 else "comparator more accurate and candidate faster (trade-off)" if ub <= lc and speed > 1 else "other")}, "C_target_attainment": {"candidate_meets": c["meets_target"], "comparator_meets": b["meets_target"], "recorded_wall_ratio_not_a_matched_error_speedup": speed}}
res["comparisons"] = cmp; res["rules"] = "A = N06 frozen rule (unchanged). B, C are post-hoc audit descriptions and do not change N06 classification."
json.dump(res, open(f"{OUT}/E3.json", "w"), indent=1)
for k, v in res["reference"].items(): print(k, "d=%.2e" % v["cross_method_disagreement_d"], "radau", v["radau_tightest"], {a: "%.1e" % b for a, b in v["cvode_tolerances_vs_tightest_cvode"].items()})
for k, v in rows.items(): print(k, {a: (("%.3e" % b) if isinstance(b, float) else b) for a, b in v.items() if a in ("E", "returned", "meets_target")})
for k, v in cmp.items(): print(k, {a: b for a, b in v.items() if a in ("A_N06_match", "B_pareto", "C_target_attainment", "A", "C")})
