"""Thresholds of the regime inequality and what it predicts on the measured kernel ratios.

A device that spends `phi F + s S + m M` per attempt instead of `F + 8 S` is cheaper when

    F/S > T(M/S) = (s - 8 + m M/S) / (1 - phi),

and its predicted cost per attempt, relative to the fresh-factor method, is

    rho(F/S, M/S) = (phi F/S + s + m M/S) / (F/S + 8).

`phi`, `s`, `m` are read from every lagged run of this research run (factorizations, stored-factor
solves and operator applications per attempt): results/UC_C3_NATIVE.jsonl (HIRES, Brusselator n = 100
and 400, Robertson) and results/UC_N3_LOCAL_n{300,600}.jsonl (full matrix). The kernel ratios F/S and
M/S are read from the sparse measurements: results/UC_K2_SPARSE_RATES_{2D,3D,SMALL}.jsonl (the
library's selection of the LU path, with the product) and results/UC_K2B_LU_PATHS_{2D,3D}.jsonl (each
path forced).

The counts come from problems that are not grid problems. Applying them to a sparse factor is a
prediction, conditional on the counts transferring; nothing here is a measurement of a lagged sparse
driver, which does not exist.

Usage: python3 -I scripts/regime_thresholds.py <results directory>
Writes <results directory>/UC_REGIME_THRESHOLDS.json.
"""
import json
import sys


def rows(path):
    with open(path) as handle:
        return [json.loads(line) for line in handle]


def main(results):
    lagged = []
    for name, label in (("UC_C3_NATIVE.jsonl", None), ("UC_N3_LOCAL_n300.jsonl", "dense-300"),
                        ("UC_N3_LOCAL_n600.jsonl", "dense-600")):
        for r in rows(f"{results}/{name}"):
            if r["arm"] == "fast":
                continue
            a = r["attempts"]
            lagged.append({
                "case": label or r["case"], "rtol": r["rtol"], "arm": r["arm"],
                "phi": r["factorizations"] / a, "s": r["solve_calls"] / a,
                "m": r["operator_applications"] / a,
            })

    def threshold(c, ms):
        return (c["s"] - 8 + c["m"] * ms) / (1 - c["phi"])

    def rho(c, fs, ms):
        return (c["phi"] * fs + c["s"] + c["m"] * ms) / (fs + 8)

    arms = ["lagged-unit", "lagged-cayley", "lagged-transport1", "lagged-transport2"]
    rtols = sorted({c["rtol"] for c in lagged}, reverse=True)
    thresholds = {}
    for arm in arms:
        for rtol in rtols:
            sel = [c for c in lagged if c["arm"] == arm and c["rtol"] == rtol]
            thresholds[f"{arm} rtol {rtol:g}"] = {
                "product_free": {c["case"]: round(threshold(c, 0.0), 1) for c in sel},
                "product_costs_a_solve": {c["case"]: round(threshold(c, 1.0), 1) for c in sel},
            }

    # kernel ratios by regime; a regime is (dimension, numeric path actually taken)
    library = rows(f"{results}/UC_K2_SPARSE_RATES_2D.jsonl") + rows(f"{results}/UC_K2_SPARSE_RATES_3D.jsonl") \
        + rows(f"{results}/UC_K2_SPARSE_RATES_SMALL.jsonl")
    forced = rows(f"{results}/UC_K2B_LU_PATHS_2D.jsonl") + rows(f"{results}/UC_K2B_LU_PATHS_3D.jsonl")
    path_of = {}
    for r in forced:
        if r["request"] == "default":
            path_of[(r["dimension"], r["n"])] = r["path"]
    # the library's path at a size the forced files do not hold: the path of the nearest size below
    def library_path(dim, n):
        known = sorted(k for (d, k) in path_of if d == dim)
        below = [k for k in known if k <= n] or known[:1]
        return path_of[(dim, below[-1])]

    regimes = {}
    for r in library:
        key = f"{r['dimension']}D, library's selection: {library_path(r['dimension'], r['n'])}"
        g = regimes.setdefault(key, {"n": [], "fs": [], "ms": []})
        g["n"].append(r["n"]); g["fs"].append(r["F_over_S"]); g["ms"].append(r["product_over_solve"])
    for r in forced:
        if r["request"] == "default":
            continue
        key = f"{r['dimension']}D, forced {r['request']}"
        g = regimes.setdefault(key, {"n": [], "fs": [], "ms": []})
        g["n"].append(r["n"]); g["fs"].append(r["F_over_S"])
    # the product was timed only with the library's selection; a product does not depend on the path
    ms_by_dim = {}
    for r in library:
        ms_by_dim.setdefault(r["dimension"], []).append(r["product_over_solve"])

    report = {}
    for key, g in sorted(regimes.items()):
        dim = int(key[0])
        ms = g["ms"] or ms_by_dim[dim]
        box = [(fs, m) for fs in (min(g["fs"]), max(g["fs"])) for m in (min(ms), max(ms))]
        entry = {
            "unknowns": [min(g["n"]), max(g["n"])],
            "F_over_S": [round(min(g["fs"]), 1), round(max(g["fs"]), 1)],
            "M_over_S": [round(min(ms), 3), round(max(ms), 3)],
            "predicted_cost_ratio": {},
        }
        for arm in arms:
            for rtol in rtols:
                sel = [c for c in lagged if c["arm"] == arm and c["rtol"] == rtol]
                values = [rho(c, fs, m) for c in sel for (fs, m) in box]
                best = min(((rho(c, fs, m), c["case"]) for c in sel for (fs, m) in box))
                entry["predicted_cost_ratio"][f"{arm} rtol {rtol:g}"] = {
                    "min": round(min(values), 2), "max": round(max(values), 2), "min_at_case": best[1],
                }
        report[key] = entry

    out = {
        "schema": "vigilode.uc20261201.regime-thresholds.v1",
        "inequality": "F/S > (s - 8 + m M/S) / (1 - phi); rho = (phi F/S + s + m M/S) / (F/S + 8)",
        "status": "prediction from counts of non-grid problems; no lagged sparse driver exists",
        "per_attempt_counts": [{k: (round(v, 3) if isinstance(v, float) else v) for k, v in c.items()} for c in lagged],
        "thresholds": thresholds,
        "regimes": report,
    }
    with open(f"{results}/UC_REGIME_THRESHOLDS.json", "w") as handle:
        json.dump(out, handle, indent=1)

    for arm in arms:
        for rtol in rtols:
            t = thresholds[f"{arm} rtol {rtol:g}"]["product_free"]
            print("%-18s rtol %-6g product-free threshold: %s" % (arm, rtol, ", ".join(f"{k} {v}" for k, v in t.items())))
    for key, e in report.items():
        print(f"\n{key}: unknowns {e['unknowns']}, F/S {e['F_over_S']}, M/S {e['M_over_S']}")
        for name, v in e["predicted_cost_ratio"].items():
            print(f"   {name:32s} {v['min']:.2f} .. {v['max']:.2f}   (min at {v['min_at_case']})")


if __name__ == "__main__":
    main(sys.argv[1])
