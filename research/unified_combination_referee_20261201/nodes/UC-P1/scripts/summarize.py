"""Summary of the LU-path measurements of node UC-P1 and the regret of candidate
default rules (owner decision OD-7).

A rule is a threshold on the library's own estimate of flops per stored entry:
supernodal above it, simplicial otherwise. The library's rule is 40, `always
simplicial` is infinity and `always supernodal` is 0. Regret of a rule on a case
is the cost of the path it picks over the cheaper path.

Usage: python3 -I summarize.py <results directory>
"""
import json
import math
import statistics
import sys


def rows(path):
    with open(path) as handle:
        return [json.loads(line) for line in handle]


def regret(cases, threshold, key):
    values = []
    for case in cases:
        pick = "supernodal" if case["flops_per_entry"] > threshold else "simplicial"
        values.append(case[key][pick] / min(case[key].values()))
    return {"max": round(max(values), 2), "geometric_mean": round(statistics.geometric_mean(values), 3)}


def main(results):
    by = {}
    for r in rows(f"{results}/UC_P1_LU_KERNEL.jsonl"):
        family = r.get("family") or f"grid{r['dimension']}"
        size = r.get("size", r.get("points_per_axis"))
        by.setdefault((family, size, r.get("h")), []).append(r)
    kernel = []
    for (family, size, h), group in sorted(by.items(), key=lambda kv: tuple(map(str, kv[0]))):
        first = group[0]
        best = {p: min(r["stage_block_ms"] for r in group if r["request"] == p) for p in ("simplicial", "supernodal")}
        kernel.append({
            "family": family, "size": size, "h": h, "n": first["n"], "nnz": first["nnz"],
            "flops_per_entry": round(first["flops_per_entry"], 2),
            "library_selects": sorted({r["path"] for r in group if r["request"] == "default"}),
            "stage_block_ms": best,
            "simplicial_over_supernodal": round(best["simplicial"] / best["supernodal"], 3),
            "simplicial_over_supernodal_per_run": [
                round(next(r["stage_block_ms"] for r in group if r["run"] == k and r["request"] == "simplicial")
                      / next(r["stage_block_ms"] for r in group if r["run"] == k and r["request"] == "supernodal"), 2)
                for k in sorted({r["run"] for r in group})],
            "largest_solve_error": max(r["solve_error_max_abs"] for r in group),
        })
    estimate = {(c["family"], c["size"]): c["flops_per_entry"] for c in kernel}

    by = {}
    for r in rows(f"{results}/UC_P1_LU_END_TO_END.jsonl"):
        by.setdefault((r["family"], r["size"], r["rtol"]), {}).setdefault(r["arm"], []).append(r)
    counted = ("accepted", "rejected", "rhs_calls", "jvp_calls", "jacobian_builds", "factorizations", "direct_solves")
    end = []
    for (family, size, rtol), arms in sorted(by.items()):
        paths = {p: arms[p] for p in ("simplicial", "supernodal")}
        entry = {"family": family, "size": size, "n": arms["default"][0]["n"], "rtol": rtol,
                 "flops_per_entry": estimate[(family, size)],
                 "accepted": arms["default"][0]["accepted"], "rejected": arms["default"][0]["rejected"],
                 "success": all(r["success"] for a in arms.values() for r in a),
                 "same_counts": all(len({r[c] for a in arms.values() for r in a}) == 1 for c in counted),
                 "instructions": {p: min(r["instructions"] for r in v) for p, v in paths.items()},
                 "cycles": {p: min(r["cycles"] for r in v) for p, v in paths.items()},
                 "wall_ms": {p: min(r["wall_ms"] for r in v) for p, v in paths.items()},
                 "instruction_spread": round(max(max(r["instructions"] for r in v) / min(r["instructions"] for r in v)
                                                 for v in paths.values()), 4)}
        for key in ("instructions", "cycles", "wall_ms"):
            entry[f"simplicial_over_supernodal_{key}"] = round(entry[key]["simplicial"] / entry[key]["supernodal"], 3)
        end.append(entry)

    rules = {}
    for name, threshold in [("library (40)", 40.0), ("20", 20.0), ("15", 15.0), ("10", 10.0), ("8", 8.0), ("6", 6.0),
                            ("4", 4.0), ("always supernodal", 0.0), ("always simplicial", math.inf)]:
        rules[name] = {"kernel_wall": regret(kernel, threshold, "stage_block_ms"),
                       "end_to_end_wall": regret(end, threshold, "wall_ms"),
                       "end_to_end_cycles": regret(end, threshold, "cycles"),
                       "end_to_end_instructions": regret(end, threshold, "instructions")}
    loads = [r["load"] for r in rows(f"{results}/UC_P1_LU_KERNEL.jsonl") + rows(f"{results}/UC_P1_LU_END_TO_END.jsonl")]
    with open(f"{results}/UC_P1_SUMMARY.json", "w") as sink:
        json.dump({"schema": "vigilode.uc20261201.p1-summary.v1",
                   "timing": "diagnostic: host not idle, best over runs; one-minute load average "
                             f"{min(loads)} to {max(loads)} on 24 hardware threads",
                   "kernel": kernel, "end_to_end": end, "rules": rules}, sink, indent=1)
    print("kernel: family size n est | simplicial/supernodal per run | library")
    for c in kernel:
        print(c["family"], c["size"], c["h"], c["n"], c["flops_per_entry"], c["simplicial_over_supernodal_per_run"], c["library_selects"])
    print("end to end: family size rtol n est | ratio wall cycles instr | same counts, success, instr spread")
    for c in end:
        print(c["family"], c["size"], c["rtol"], c["n"], c["flops_per_entry"],
              *(c[f"simplicial_over_supernodal_{k}"] for k in ("wall_ms", "cycles", "instructions")),
              c["same_counts"], c["success"], c["instruction_spread"])
    for name, value in rules.items():
        print(name, value)


if __name__ == "__main__":
    main(sys.argv[1])
