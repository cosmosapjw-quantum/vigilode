"""Gate evaluation of node UC-P2 (preregistration addendum in PREREGISTRATION.md).

Reads results/UC_P2_*.jsonl, writes UC_P2_SUMMARY.json with every criterion and the verdict.
"""
import glob, json, os

HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.path.join(HERE, "..", "results")
rows = {}
for path in sorted(glob.glob(os.path.join(RESULTS, "UC_P2_[23]D_m*.jsonl"))):
    for line in open(path):
        r = json.loads(line)
        rows[(r["dimension"], r["points_per_axis"], r["rtol"], r["arm"])] = r

SPARSE, SHIPPED, P2 = "sparse-direct-supernodal", "matrix-free", "matrix-free-p2"
PRIMARY, SECONDARY = "matrix-free-p2-dirichlet", "matrix-free-p2-periodic"
SIZES = [(2, 48), (2, 96), (2, 160), (3, 16), (3, 24)]
RTOLS = [1e-4, 1e-6]


def gate(arm):
    a1 = [
        {"dim": d, "m": m, "rtol": t, "rejected": rows[d, m, t, arm]["rejected"],
         "rejected_sparse": rows[d, m, t, SPARSE]["rejected"],
         "linear_solve_failures": rows[d, m, t, arm]["linear_solve_failures"]}
        for d, m in SIZES for t in RTOLS]
    a1_ok = all(r["rejected"] <= r["rejected_sparse"] and r["linear_solve_failures"] == 0 for r in a1)
    per = {t: rows[2, 96, t, arm]["jvp_per_accepted"] / rows[2, 96, t, SHIPPED]["jvp_per_accepted"] for t in RTOLS}
    wall = {t: rows[3, 24, t, arm]["wall_ms_median"] / rows[3, 24, t, P2]["wall_ms_median"] for t in RTOLS}
    growth = {t: rows[2, 96, t, arm]["columns_per_stage_solve"] / rows[2, 48, t, arm]["columns_per_stage_solve"] for t in RTOLS}
    return {
        "A1": {"holds": a1_ok, "cases": a1},
        "A2": {"holds": all(v <= 0.2 for v in per.values()), "bound": 0.2, "jvp_per_accepted_over_shipped": per},
        "A3": {"holds": all(v <= 0.7 for v in wall.values()), "bound": 0.7, "wall_over_p2_3d_m24": wall},
        "K1": {"fires": any(v > 1.5 for v in growth.values()), "bound": 1.5, "columns_m96_over_m48": growth},
        "K2": {"fires": any(1 / v < 3 for v in per.values()), "bound": 3, "reduction": {t: 1 / v for t, v in per.items()}},
    }


g = gate(PRIMARY)
killed = g["K1"]["fires"] or g["K2"]["fires"]
ok = all(g[k]["holds"] for k in ("A1", "A2", "A3"))
verdict = "FAIL (kill)" if killed else ("PASS" if ok else "FAIL (acceptance; no kill)")
table = []
for d, m in SIZES:
    for t in RTOLS:
        s = rows[d, m, t, SPARSE]
        for arm in (SPARSE, SHIPPED, P2, PRIMARY, SECONDARY):
            r = rows[d, m, t, arm]
            table.append({"dim": d, "m": m, "rtol": t, "arm": arm, "accepted": r["accepted"], "rejected": r["rejected"],
                          "jvp_per_accepted": r["jvp_per_accepted"], "columns_per_stage_solve": r.get("columns_per_stage_solve"),
                          "wall_ms_median": r["wall_ms_median"], "runs": r["runs"],
                          "wall_over_sparse": r["wall_ms_median"] / s["wall_ms_median"],
                          "wall_over_p2": r["wall_ms_median"] / rows[d, m, t, P2]["wall_ms_median"],
                          "error_tol_units": r["error_tol_units"]})
out = {"schema": "vigilode.uc20261201.p2-summary.v1", "wall_time": "diagnostic; one pinned core; 2D one run, 3D median of five",
       "primary_gate": g, "verdict": verdict, "secondary_descriptive": gate(SECONDARY), "table": table}
json.dump(out, open(os.path.join(RESULTS, "UC_P2_SUMMARY.json"), "w"), indent=1)
print(verdict)
for k in ("A2", "A3", "K1", "K2"):
    print(k, g[k])
for r in table:
    if r["arm"] in (PRIMARY, SECONDARY):
        print(r["dim"], r["m"], r["rtol"], r["arm"], "/sparse %.2f /p2 %.3f" % (r["wall_over_sparse"], r["wall_over_p2"]))
