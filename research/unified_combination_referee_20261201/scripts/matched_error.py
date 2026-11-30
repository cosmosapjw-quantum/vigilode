"""Counters of the emulations E3 and E7 at a matched end-point error, by interpolation.

`e3_analyze.py` compares arms at an error ceiling: the cheapest run of the decade grid of tolerances
whose error is at most the ceiling. That rule favours the arm whose run lands closer to the ceiling
(the errors of two qualifying runs can differ by up to a decade, about a factor 1.6 in steps for a
method of order 5). This script interpolates every counter log-log in the end-point error between the
two runs that bracket the target, so that arms are compared at the same error. An arm that does not
bracket the target is reported as null. Emulation: predictions for planning, not library results.

Usage: python3 -I scripts/matched_error.py <results directory>
Reads E3_RESULTS.json, E4_HELD_STEP.json and E7_STALE_SCALED_W.json; writes MATCHED_ERROR_SUMMARY.json.
"""
import json
import math
import sys

TARGETS = [1e-6, 1e-8]
FIELDS = ["accepted", "nlu", "njev", "nsolve"]


def matched(rows, arm, target, field):
    pts = sorted((r["error"], r[field]) for r in rows
                 if r["arm"] == arm and r["completed"] and r.get("error") and r["error"] > 0
                 and r.get(field) is not None)
    lo = [p for p in pts if p[0] <= target]
    hi = [p for p in pts if p[0] >= target]
    if not lo or not hi:
        return None
    a, b = lo[-1], hi[0]
    if a[0] == b[0]:
        return float(a[1])
    t = (math.log(target) - math.log(a[0])) / (math.log(b[0]) - math.log(a[0]))
    fa, fb = max(a[1], 1e-300), max(b[1], 1e-300)
    return math.exp(math.log(fa) + t * (math.log(fb) - math.log(fa)))


def table(source):
    data = json.load(open(source))
    out = {}
    for problem in data["problems"]:
        rows = problem["rows"]
        arms = sorted({r["arm"] for r in rows})
        entry = {"reference_ok": bool(problem.get("reference_ok", True))}
        for target in TARGETS:
            block = {}
            base = matched(rows, "rodas5p/fresh", target, "accepted")
            for arm in arms:
                values = {f: matched(rows, arm, target, f) for f in FIELDS}
                if values["accepted"] is None:
                    block[arm] = None
                    continue
                block[arm] = {
                    "accepted": round(values["accepted"], 1),
                    "factorizations": None if values["nlu"] is None else round(values["nlu"], 1),
                    "jacobians": None if values["njev"] is None else round(values["njev"], 1),
                    "steps_over_rodas5p_fresh": None if base is None else round(values["accepted"] / base, 2),
                }
            entry[f"{target:g}"] = block
        out[problem["problem"]] = entry
    return out


def main(results):
    summary = {
        "schema": "vigilode.uc20261201.matched-error.v1",
        "rule": "log-log interpolation in the end-point error between the two bracketing runs",
        "status": "emulation; predictions for planning",
        "E3": table(f"{results}/E3_RESULTS.json"),
        "E4": table(f"{results}/E4_HELD_STEP.json"),
        "E7": table(f"{results}/E7_STALE_SCALED_W.json"),
    }
    json.dump(summary, open(f"{results}/MATCHED_ERROR_SUMMARY.json", "w"), indent=1)
    e3 = summary["E3"]
    for name, entry in e3.items():
        for target in TARGETS:
            block = entry[f"{target:g}"]
            r, b = block.get("rodas5p/fresh"), block.get("scipy/BDF")
            w = block.get("w5r13/fresh")
            if not r:
                print(f"E3 {name} at {target:g}: rodas5p/fresh does not bracket the target")
                continue
            line = f"E3 {name:17s} at {target:g}: RODAS5P steps {r['accepted']:7.1f} LU {r['factorizations']:7.1f} J {r['jacobians']:7.1f}"
            if b:
                line += f" | BDF steps x{b['accepted'] / r['accepted']:.2f} LU x{b['factorizations'] / r['factorizations']:.2f} J x{b['jacobians'] / r['jacobians']:.3f}"
            if w:
                line += f" | W5-RADAU13 exact J steps x{w['steps_over_rodas5p_fresh']}"
            print(line + ("" if entry["reference_ok"] else "   [reference not valid]"))
    for label in ("E4", "E7"):
        for name, entry in summary[label].items():
            for target in TARGETS:
                block = entry[f"{target:g}"]
                parts = [f"{arm.replace('-scaled', '')} x{v['steps_over_rodas5p_fresh']}"
                         for arm, v in block.items()
                         if v and arm != "rodas5p/fresh" and not arm.startswith("scipy/")
                         and v["steps_over_rodas5p_fresh"] is not None]
                print(f"{label} {name:17s} at {target:g}: " + (", ".join(parts) if parts else "no arm brackets the target"))


if __name__ == "__main__":
    main(sys.argv[1])
