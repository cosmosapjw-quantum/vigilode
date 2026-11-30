#!/usr/bin/env python3
"""Summary of the route comparison UC-C5 (`examples/uc_grid_routes`): one row per grid.

Usage: c5_summarize.py <UC_C5_ROUTES_2D.jsonl> <UC_C5_ROUTES_3D.jsonl> <out.json>
"""
import json
import sys

ARMS = ["sparse-direct", "banded", "matrix-free", "matrix-free-p2"]


def main(paths, out):
    rows = [json.loads(line) for p in paths for line in open(p)]
    grids = {}
    for r in rows:
        key = (r["dimension"], r["points_per_axis"], r["n"])
        grids.setdefault(key, {}).setdefault(r["rtol"], {})[r["arm"]] = r
    table = []
    for (dim, m, n), by_rtol in sorted(grids.items()):
        entry = {"dimension": dim, "points_per_axis": m, "n": n, "by_rtol": {}}
        for rtol, arms in sorted(by_rtol.items(), reverse=True):
            sparse = arms["sparse-direct"]
            cell = {"accepted_sparse": sparse["accepted"], "colours": sparse.get("colours"),
                    "error_tol_units_sparse": sparse["error_tol_units"], "arms": {}}
            for a in ARMS:
                r = arms.get(a)
                if r is None:
                    cell["arms"][a] = None
                    continue
                cell["arms"][a] = {
                    "wall_s": r["wall_ms"] / 1e3, "wall_over_sparse": r["wall_ms"] / sparse["wall_ms"],
                    "accepted": r.get("accepted"), "rejected": r.get("rejected"),
                    "jvp_calls": r.get("jvp_calls"), "factorizations": r.get("factorizations"),
                    "linear_iterations": r.get("linear_iterations"),
                    "error_tol_units": r.get("error_tol_units"),
                    "same_steps_as_sparse": r.get("accepted") == sparse["accepted"] and r.get("rejected") == 0,
                }
            best = min((a for a in ARMS if cell["arms"][a]), key=lambda a: cell["arms"][a]["wall_s"])
            cell["fastest"] = best
            entry["by_rtol"][f"{rtol:g}"] = cell
        table.append(entry)
    json.dump({"schema": "vigilode.uc20261201.c5-summary.v1", "wall_time": "one run, diagnostic",
               "grids": table}, open(out, "w"), indent=1)
    for e in table:
        for rtol, c in e["by_rtol"].items():
            cells = []
            for a in ARMS:
                x = c["arms"][a]
                cells.append("-" if x is None else f"{x['wall_s']:.2f}s x{x['wall_over_sparse']:.2f}"
                             + ("" if x["same_steps_as_sparse"] else f" r{x['rejected']}"))
            print(f"{e['dimension']}D m={e['points_per_axis']:3d} n={e['n']:6d} rtol={rtol:6s} "
                  f"col={c['colours']} acc={c['accepted_sparse']:3d} | " + " | ".join(cells)
                  + f" | fastest: {c['fastest']}")


if __name__ == "__main__":
    main(sys.argv[1:3], sys.argv[3])
