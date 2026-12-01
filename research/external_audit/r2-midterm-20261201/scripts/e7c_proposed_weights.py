"""E7C: offline alternative opportunity weights (audit proposal). Reads stored records only; no weight file is read for writing or changed.
q_proposed = the time share of the phase; the Amdahl bound is 1/(1 - share); recorded vectors are copied from the N01 weight record and the N03 update.
Usage: e7c_proposed_weights.py <E7.json> <out json>"""
import json, os, sys
E7, OUT = sys.argv[1:3]; ROOT = os.environ.get("AUDIT_REPO_ROOT") or os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../../.."))
R = ROOT + "/research/vigilode_r2"; ph = json.load(open(E7))["opportunity_certified"]["phases"]
w1 = json.load(open(R + "/R2-N01/MATHHARNESS_WEIGHTS.json"))["opportunity"]["certified"]; q3 = json.load(open(R + "/R2-N03/MATHHARNESS_UPDATE.json"))["state"]["opportunity"]["certified"]
rows = [{"phase": k, "time_share": v["time_share"], "proposed_q_time_only": v["time_share"], "amdahl_bound_if_removed": round(1 / (1 - v["time_share"]), 4), "recorded_observed_vector_N01": round(w1["observed"][k], 4), "recorded_stored_q_after_N01": w1["after"][k], "recorded_q_after_N03": q3[k]} for k, v in ph.items()]
rows.sort(key=lambda r: -r["time_share"])
out = {"note": "offline alternative (audit proposal, weight files unchanged): q = normalised time share only; the Amdahl bound is the ideal speed-up if the phase vanished; arms are implementation × scope × tolerance, not method classes", "opportunity_certified": rows,
       "proposed_arms": [{"arm": "N02 workspace reuse × certified route × tolerance 1e-4,1e-8", "trials": 1}, {"arm": "N03 B prepared direct × affine P1..P8 × tolerances", "trials": 1}, {"arm": "N03 A prepared GMRES × affine P1..P8", "trials": 1}, {"arm": "N05 six-colour × sphere 16x32/32x64", "trials": 1}, {"arm": "sparse direct × UC-S1 64x128/96x192 × work-precision (audit E4L, not a qualification)", "trials": "audit only"}],
       "policy_parameters_not_evaluated": ["rho = 1/2", "equal weight per family", "separate fallback-route q"]}
json.dump(out, open(OUT, "w"), indent=1, ensure_ascii=False)
