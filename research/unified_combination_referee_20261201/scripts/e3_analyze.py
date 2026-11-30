#!/usr/bin/env python3
"""Summary of E3 (`e3_frozen_factor.py`): counters at matched end-point error.

For every problem and every error ceiling the cheapest completed run of each arm whose
end-point error is at most the ceiling is taken (no interpolation between tolerances). The
cost orderings are by counters only:
  lu      factorizations
  jac     Jacobian evaluations
  solves  applications of a stored factor plus products by a Jacobian (the two O(n^2) kernels
          of a full matrix)
  rhs     right-hand-side calls
`break_even_F_over_S` of a lagged arm against `rodas5p/fresh` is
(solves_arm - solves_fresh) / (lu_fresh - lu_arm): the ratio of the cost of one factorization
to the cost of one O(n^2) kernel above which the arm is cheaper in these two kernels.
Usage: e3_analyze.py <E3_RESULTS.json> <out.json>
"""
import json
import sys

CEILINGS = [1e-4, 1e-6, 1e-8]


def cheapest(rows, ceiling, key):
    ok = [r for r in rows if r["completed"] and r["error"] is not None and r["error"] <= ceiling]
    return min(ok, key=key) if ok else None


def main(src, out):
    d = json.load(open(src))
    summary = {"schema": "vigilode.uc20261201.e3-summary.v1", "source": src.rsplit("/", 1)[-1],
               "ceilings": CEILINGS, "rule": "cheapest completed run with error <= ceiling; no interpolation",
               "problems": []}
    for p in d["problems"]:
        arms = {}
        for r in p["rows"]:
            arms.setdefault(r["arm"], []).append(r)
        entry = {"problem": p["problem"], "n": p["n"], "banded": p["banded"],
                 "reference_proxy": p["reference_proxy"],
                 "reference_valid": bool(p["reference_ok"] and p["reference_proxy"] < 1e-6),
                 "matched": []}
        for c in CEILINGS:
            table = {}
            for arm, rows in arms.items():
                external = arm.startswith("scipy/")
                key = (lambda r: (r["nlu"], r["nfev"])) if external else \
                      (lambda r: (r["nlu"], r["nsolve"] + r["nmatvec"]))
                r = cheapest(rows, c, key)
                if r is None:
                    table[arm] = None
                    continue
                row = {"rtol": r["rtol"], "error": r["error"], "accepted": r["accepted"],
                       "rhs": r["nfev"], "jac": r["njev"], "lu": r["nlu"]}
                if not external:
                    row.update(solves=r["nsolve"] + r["nmatvec"], factor_solves=r["nsolve"],
                               jacobian_products=r["nmatvec"], rejected=r["rejected"],
                               refreshes=r["refreshes"])
                table[arm] = row
            fresh = table.get("rodas5p/fresh")
            if fresh:
                for arm, row in table.items():
                    if row and arm.startswith("rodas5p/") and arm != "rodas5p/fresh" and "solves" in row:
                        saved = fresh["lu"] - row["lu"]
                        extra = row["solves"] - fresh["solves"]
                        row["break_even_F_over_S"] = (extra / saved) if saved > 0 else None
            entry["matched"].append({"error_ceiling": c, "arms": table})
        summary["problems"].append(entry)
    json.dump(summary, open(out, "w"), indent=1)
    for e in summary["problems"]:
        print(f"\n== {e['problem']} n={e['n']} reference_valid={e['reference_valid']}")
        for m in e["matched"]:
            print(f"  error <= {m['error_ceiling']:.0e}")
            for arm, row in m["arms"].items():
                if row is None:
                    print(f"    {arm:30s} -")
                    continue
                extra = ""
                if "solves" in row:
                    be = row.get("break_even_F_over_S")
                    extra = f" solves={row['solves']:7d} refresh={row['refreshes']:5d}" + \
                            (f" F/S*={be:7.1f}" if be else "")
                print(f"    {arm:30s} rtol={row['rtol']:.0e} acc={row['accepted']:6d} rhs={row['rhs']:7d} "
                      f"jac={row['jac']:6d} lu={row['lu']:6d}{extra}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
