#!/usr/bin/env python3
"""UC-W1 gate: matched-error comparison, as fixed in PREREGISTRATION.md.

Usage: summarize.py <results dir> -> writes UC_W1_SUMMARY.json there and prints the gate.
"""
import json
import math
import pathlib
import statistics
import sys

COUNTS = ["accepted", "attempts", "rhs_calls", "jvp_calls", "jacobian_builds", "factorizations",
          "direct_solves", "wall"]


def rows(path):
    out = {}
    for line in path.read_text().splitlines():
        r = json.loads(line)
        r["wall"] = statistics.median(r["wall_ms"])
        r["attempts"] = r["accepted"] + r["rejected"]
        out.setdefault(r["arm"], []).append(r)
    for arm in out.values():
        arm.sort(key=lambda r: -r["rtol"])
    return out


def at_error(arm, target):
    """Log-log interpolation between the tightest pair of adjacent completed tolerances
    that brackets the target."""
    best = None
    for loose, tight in zip(arm, arm[1:]):
        a, b = loose["error"], tight["error"]
        if a is None or b is None or not (a >= target >= b) or a <= 0 or b <= 0:
            continue
        best = (loose, tight)
    if best is None:
        return None
    loose, tight = best
    s = 0.0 if loose["error"] == tight["error"] else \
        math.log(loose["error"] / target) / math.log(loose["error"] / tight["error"])
    point = {"rtol_pair": [loose["rtol"], tight["rtol"]], "position": s}
    for k in COUNTS:
        u, v = loose[k], tight[k]
        point[k] = math.exp((1 - s) * math.log(u) + s * math.log(v)) if u > 0 and v > 0 \
            else (1 - s) * u + s * v
    return point


def main():
    d = pathlib.Path(sys.argv[1])
    summary, sizes = {}, {}
    for dim, m in [(2, 96), (2, 160), (3, 20), (3, 24)]:
        p = d / f"UC_W1_{dim}D_{m}.jsonl"
        data = rows(p)
        base_name = "rodas5p-sparse" if dim == 2 else "rodas5p-p2"
        base = data[base_name]
        gate_row = min(base, key=lambda r: abs(math.log(r["rtol"] / 1e-6)))
        target = gate_row["error"]
        size = {"baseline": base_name, "target_error": target,
                "baseline_at_1e-6": {k: gate_row[k] for k in COUNTS},
                "baseline_wall_spread": [min(gate_row["wall_ms"]), max(gate_row["wall_ms"])]}
        for arm in ("w5", "w5-no-monitor"):
            point = at_error(data[arm], target)
            size[arm] = point
            if point:
                size[arm + "_ratio"] = {k: point[k] / gate_row[k] for k in
                                        ("accepted", "wall", "rhs_calls", "attempts")}
        size["descriptive"] = {}
        for goal in (1e-6, 1e-8):
            b, c = at_error(base, goal), at_error(data["w5"], goal)
            size["descriptive"][f"{goal:g}"] = None if not (b and c) else {
                "accepted_ratio": c["accepted"] / b["accepted"], "wall_ratio": c["wall"] / b["wall"]}
        size["incomplete_w5"] = [r["rtol"] for r in data["w5"] if not r["success"]]
        size["w5_stops"] = [r["stop"] for r in data["w5"] if r["stop"]]
        sizes[f"{dim}D_{m}"] = size
    summary["sizes"] = sizes
    wall = {k: (v["w5_ratio"]["wall"] if v["w5"] else None) for k, v in sizes.items()}
    step = {k: (v["w5_ratio"]["accepted"] if v["w5"] else None) for k, v in sizes.items()}
    two = ["2D_96", "2D_160"]
    a0 = all(v["w5"] for v in sizes.values())
    a1 = a0 and all(wall[k] <= 0.8 for k in two)
    a2 = a0 and all(step[k] <= 1.3 for k in sizes)
    k1 = a0 and all(wall[k] >= 1.0 for k in two)
    k2 = any(s is not None and s > 1.5 for s in step.values())
    summary["gate"] = {"wall_ratio": wall, "step_ratio": step, "A0_bracketed": a0,
                       "A1_wall_2d": a1, "A2_steps": a2, "K1_wall": k1, "K2_steps": k2,
                       "verdict": "PASS" if a0 and a1 and a2 and not (k1 or k2) else "FAIL",
                       "killed": bool(k1 or k2)}
    (d / "UC_W1_SUMMARY.json").write_text(json.dumps(summary, indent=1) + "\n")
    print(json.dumps(summary["gate"], indent=1))


main()
