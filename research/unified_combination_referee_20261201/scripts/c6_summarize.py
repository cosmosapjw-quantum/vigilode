"""Summary of node UC-C6: the two numeric paths of the sparse LU.

Reads results/UC_K2B_LU_PATHS_{2D,3D}.jsonl (kernel level: one factorization and
one solve per path) and results/UC_C6_SPARSE_PATHS.jsonl (end to end: the sparse
stage client on the library's selection and on the supernodal path) and writes
results/UC_C6_SUMMARY.json. Wall times are diagnostic; every ratio is reported
per run and as the range over the runs.

Usage: python3 -I scripts/c6_summarize.py <results directory>
"""
import json
import sys


def rows(path):
    with open(path) as handle:
        return [json.loads(line) for line in handle]


def main(results):
    kernel = []
    for name in ("UC_K2B_LU_PATHS_2D.jsonl", "UC_K2B_LU_PATHS_3D.jsonl"):
        by = {}
        for r in rows(f"{results}/{name}"):
            by.setdefault((r["dimension"], r["points_per_axis"], r["n"]), {}).setdefault(r["request"], []).append(r)
        for (dim, m, n), req in sorted(by.items()):
            entry = {"dimension": dim, "points_per_axis": m, "n": n,
                     "library_selects": sorted({r["path"] for r in req["default"]})}
            for request in ("simplicial", "supernodal"):
                entry[request] = {
                    "factor_ms": [round(r["factor_ms"], 3) for r in req[request]],
                    "solve_ms": [round(r["solve_ms"], 4) for r in req[request]],
                    "factor_over_solve": [round(r["F_over_S"], 1) for r in req[request]],
                    "stage_block_ms": [round(r["stage_block_ms"], 3) for r in req[request]],
                }
            entry["stage_block_simplicial_over_supernodal"] = [
                round(a["stage_block_ms"] / b["stage_block_ms"], 2)
                for a, b in zip(req["simplicial"], req["supernodal"])
            ]
            kernel.append(entry)

    by = {}
    for r in rows(f"{results}/UC_C6_SPARSE_PATHS.jsonl"):
        by.setdefault((r["dimension"], r["points_per_axis"], r["n"], r["rtol"]), {}).setdefault(r["run"], {})[r["arm"]] = r
    end_to_end = []
    counted = ("accepted", "rejected", "rhs_calls", "jvp_calls", "jacobian_builds", "factorizations", "direct_solves")
    for (dim, m, n, rtol), runs in sorted(by.items()):
        ratios, same_counts, same_error = [], True, True
        for run in sorted(runs):
            default, supernodal = runs[run]["sparse-direct"], runs[run]["sparse-direct-supernodal"]
            ratios.append(round(default["wall_ms"] / supernodal["wall_ms"], 2))
            same_counts &= all(default[c] == supernodal[c] for c in counted)
            same_error &= abs(default["error_tol_units"] - supernodal["error_tol_units"]) <= 1e-6 * abs(default["error_tol_units"])
        first = runs[min(runs)]
        end_to_end.append({
            "dimension": dim, "points_per_axis": m, "n": n, "rtol": rtol,
            "accepted": first["sparse-direct"]["accepted"], "rejected": first["sparse-direct"]["rejected"],
            "wall_ms_library_selection": [round(runs[r]["sparse-direct"]["wall_ms"], 1) for r in sorted(runs)],
            "wall_ms_supernodal": [round(runs[r]["sparse-direct-supernodal"]["wall_ms"], 1) for r in sorted(runs)],
            "library_selection_over_supernodal": ratios,
            "same_steps_and_counters": same_counts, "same_error_to_1e-6_relative": same_error,
        })

    selects = {(k["dimension"], k["n"]): k["library_selects"] for k in kernel}
    summary = {
        "schema": "vigilode.uc20261201.c6-summary.v1",
        "wall_time": "best of 3 (factorization) and of 7 (solve) at kernel level; one run per arm end to end; two runs of each; diagnostic",
        "library_selection_rule": "faer 0.24.4, factorize_symbolic_lu: supernodal if (estimated flops)/(estimated stored entries) > 40 * threshold, threshold 1.0 by default",
        "largest_order_on_the_simplicial_path": {
            "2D": max(n for (d, n), s in selects.items() if d == 2 and s == ["simplicial"]),
            "3D": max(n for (d, n), s in selects.items() if d == 3 and s == ["simplicial"]),
        },
        "smallest_order_on_the_supernodal_path": {
            "2D": min(n for (d, n), s in selects.items() if d == 2 and s == ["supernodal"]),
            "3D": min(n for (d, n), s in selects.items() if d == 3 and s == ["supernodal"]),
        },
        "kernel": kernel,
        "end_to_end": end_to_end,
    }
    with open(f"{results}/UC_C6_SUMMARY.json", "w") as handle:
        json.dump(summary, handle, indent=1)
    for k in kernel:
        print("%dD n=%6d library=%-10s  F/S simplicial %s  supernodal %s  block ratio %s" % (
            k["dimension"], k["n"], "/".join(k["library_selects"]),
            k["simplicial"]["factor_over_solve"], k["supernodal"]["factor_over_solve"],
            k["stage_block_simplicial_over_supernodal"]))
    for e in end_to_end:
        print("%dD n=%6d rtol %g  default %s ms  supernodal %s ms  ratio %s  same counts %s" % (
            e["dimension"], e["n"], e["rtol"], e["wall_ms_library_selection"], e["wall_ms_supernodal"],
            e["library_selection_over_supernodal"], e["same_steps_and_counters"]))


if __name__ == "__main__":
    main(sys.argv[1])
