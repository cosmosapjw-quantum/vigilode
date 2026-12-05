"""Compare retained base/new cache probe blocks; fail closed on semantic mismatch.

Usage: python3 analyze_cache_pairs.py --out new.json --pair A1.json B1.json ...
Only writes a new explicit output path. This is a diagnostic summary, not G0 evidence.
"""
from pathlib import Path
import argparse
import json
import math
import statistics

KEYS = ("route", "dimension", "interior_queries", "lifted", "iteration", "workspace_reused")
EXACT = ("complete", "final_time_bits", "final_state_bits", "requested_times_bits",
         "sample_bits", "work_counters_debug", "stats")


def records(path):
    data = json.loads(Path(path).read_text())
    if data.get("schema") != "vigilode.frg-dense-cache-probe.v1" or data.get("allocator_instrumented"):
        raise ValueError(f"not a non-instrumented finite cache probe: {path}")
    if not data.get("all_complete"):
        raise ValueError(f"incomplete arm: {path}")
    rows = {tuple(row[k] for k in KEYS): row for row in data["records"]}
    if len(rows) != len(data["records"]):
        raise ValueError(f"duplicate record identity: {path}")
    return rows


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--pair", nargs=2, action="append", required=True)
    args = parser.parse_args()
    failures, groups, blocks = [], {}, []
    for block, (base_file, new_file) in enumerate(args.pair):
        a, b = records(base_file), records(new_file)
        if set(a) != set(b):
            raise ValueError(f"arm case keys differ in block {block}")
        technical = {}
        for key in sorted(a):
            x, y = a[key], b[key]
            for field in EXACT:
                if x[field] != y[field]:
                    failures.append({"block": block, "case": list(key), "field": field})
            case = key[:4] + (key[5],)
            metric = "integration_output_ns" if key[5] else "solver_setup_plus_integration_output_ns"
            if min(x[metric], y[metric]) <= 0:
                raise ValueError("nonpositive timing")
            technical.setdefault(case, []).append(math.log(x[metric] / y[metric]))
        medians = []
        for case, logs in sorted(technical.items()):
            delta = statistics.median(logs)
            groups.setdefault(case, []).append(delta)
            medians.append({"case": list(case), "technical_repetitions": len(logs),
                            "paired_log_ratios": logs, "block_median_log_ratio": delta})
        blocks.append({"block": block, "base": base_file, "candidate": new_file,
                       "case_observations": medians})
    summary = [{"case": list(k), "independent_blocks": len(v),
                "speed_ratio_exp_median_block_log": math.exp(statistics.median(v)),
                "min_block_speed_ratio": math.exp(min(v)),
                "max_block_speed_ratio": math.exp(max(v))}
               for k, v in sorted(groups.items())]
    result = {"schema": "vigilode.frg-cache-paired-diagnostic.v1",
              "all_native_semantics_equal": not failures, "semantic_mismatches": failures,
              "independent_blocks": len(blocks), "blocks": blocks, "summary": summary,
              "scope": "Shared-host case-level diagnostic; no confidence or qualification claim. Three technical repeats are one block.",
              "G0_achieved_by_this_analysis": False}
    with Path(args.out).open("x") as stream:
        json.dump(result, stream, indent=2)
        stream.write("\n")
    print(json.dumps({"all_native_semantics_equal": not failures,
                      "independent_blocks": len(blocks), "cases": len(summary)}))
    raise SystemExit(0 if not failures else 1)


if __name__ == "__main__":
    main()
