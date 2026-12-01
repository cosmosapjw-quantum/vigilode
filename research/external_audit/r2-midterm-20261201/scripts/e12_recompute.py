"""E12 (reproducible version): recompute three representative past claims from the stored raw rows of the base commit.
N11: summed elapsed seconds of the certified policies against policy 0. UC-W1: accepted-step and wall ratio of W5 against the gate's baseline (RODAS5P sparse in 2D, the P2 policy in 3D) at equal achieved error (log-log interpolation of raw rows, tightest bracket).
Mid-adversarial 2026-11-29: fastest external arm time over P1 time at each common error ceiling. Usage: e12_recompute.py <repo root> <out json>"""
import json, math, statistics as st, sys
R, OUT = sys.argv[1:3]; out = {}
p = json.load(open(f"{R}/research/vigilode_v03/N11/PILOT_RESULTS.json"))
tot = {k: sum(r["elapsed_seconds"] for r in p["runs"] if r["policy"] == k) for k in (0, 1, 2)}
pair = lambda k: {(r["id"], r["tol"]): r["elapsed_seconds"] for r in p["runs"] if r["policy"] == k}
out["V03-N11"] = {"runs_per_policy": {k: sum(1 for r in p["runs"] if r["policy"] == k) for k in (0, 1, 2)}, "sum_elapsed_ratio_policy1_over_0": tot[1] / tot[0], "sum_elapsed_ratio_policy2_over_0": tot[2] / tot[0],
    "median_per_config_ratio": [st.median(pair(k)[q] / pair(0)[q] for q in pair(0)) for k in (1, 2)], "reported": [2.7883, 2.6981]}
W = f"{R}/research/unified_combination_referee_20261201/nodes/UC-W1/results"; out["UC-W1"] = {"reported_steps_2D": [1.666, 1.973], "reported_wall_2D": [1.450, 1.743], "sizes": {}}
for tag in ("2D_96", "2D_160", "3D_20", "3D_24"):
    rows = [json.loads(l) for l in open(f"{W}/UC_W1_{tag}.jsonl")]
    barm = "rodas5p-p2" if tag.startswith("3D") else "rodas5p-sparse"   # the gate's baseline: the fastest RODAS5P route of that dimension
    base = [r for r in rows if r["arm"] == barm and abs(r["rtol"] - 1e-6) < 1e-12][0]; Eb = base["error"]
    w5 = sorted((r for r in rows if r["arm"] == "w5" and r["success"]), key=lambda r: -r["rtol"])
    brackets = [(a, b) for a, b in zip(w5[:-1], w5[1:]) if a["error"] >= Eb >= b["error"]]   # neighbours in the tolerance ladder whose errors straddle the baseline error
    if not brackets: out["UC-W1"]["sizes"][tag] = {"error": "no bracket"}; continue
    def at(br):
        a, b = br; f = (math.log(Eb) - math.log(a["error"])) / (math.log(b["error"]) - math.log(a["error"]))
        lin = lambda x, y: math.exp(math.log(x) + f * (math.log(y) - math.log(x)))
        return {"bracket_rtol": [a["rtol"], b["rtol"]], "accepted_ratio": lin(a["accepted"], b["accepted"]) / base["accepted"], "wall_ratio": lin(st.median(a["wall_ms"]), st.median(b["wall_ms"])) / st.median(base["wall_ms"])}
    out["UC-W1"]["sizes"][tag] = {"baseline_arm": barm, "baseline_error": Eb, "tightest_bracket(used by the gate)": at(brackets[-1]), "all_brackets": [at(b) for b in brackets]}
m = json.load(open(f"{R}/docs/vigilode_mid_adversarial_20261129/MID_SUMMARY.json"))
internal = ("P1", "P2", "S"); res = {}
for auth in ("original", "fine_supplement"):
    q = [x for x in m["matches"] if x["authority"] == auth and x["task"] == "grid101"]; r = []
    for x in q:
        ext = [v["ns"] for k, v in x["best"].items() if k not in internal and not k.startswith("vigilode") and v.get("ok")]
        if ext and x["best"].get("P1", {}).get("ok"): r.append(min(ext) / x["best"]["P1"]["ns"])
    res[auth] = {"targets": len(q), "with_both": len(r), "median_fastest_external_over_P1": st.median(r) if r else None, "P1_wins": sum(v > 1 for v in r)}
out["mid_adversarial_grid101"] = {**res, "reported": {"original": 0.0163, "fine": 0.0476}, "external_arms_are": "every arm of the match that is not P1/P2/S and not a vigilode arm"}
json.dump(out, open(OUT, "w"), indent=1); print(json.dumps(out, indent=1))
