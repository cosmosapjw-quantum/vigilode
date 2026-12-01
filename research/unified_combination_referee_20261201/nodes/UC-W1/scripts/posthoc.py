#!/usr/bin/env python3
"""UC-W1, written after the gate (decides nothing): sensitivity of the verdict to the bracketing rule, the
same-tolerance comparison, and kernel costs by least squares over the ladder.
Usage: posthoc.py <results dir> -> UC_W1_POSTHOC.json"""
import json
import math
import pathlib
import statistics
import sys

import numpy as np

d = pathlib.Path(sys.argv[1])
out = {}
for dim, m in [(2, 96), (2, 160), (3, 20), (3, 24)]:
    arms = {}
    for line in (d / f"UC_W1_{dim}D_{m}.jsonl").read_text().splitlines():
        r = json.loads(line)
        r["wall"] = statistics.median(r["wall_ms"])
        arms.setdefault(r["arm"], []).append(r)
    base = arms["rodas5p-sparse" if dim == 2 else "rodas5p-p2"]
    b = min(base, key=lambda r: abs(math.log(r["rtol"] / 1e-6)))
    size = {}
    for name in ("w5", "w5-no-monitor"):
        a = arms[name]
        pairs = []
        for lo, hi in zip(a, a[1:]):
            if lo["error"] >= b["error"] >= hi["error"]:
                s = math.log(lo["error"] / b["error"]) / math.log(lo["error"] / hi["error"])
                at = lambda k: math.exp((1 - s) * math.log(lo[k]) + s * math.log(hi[k]))
                pairs.append({"rtol": [lo["rtol"], hi["rtol"]], "steps": at("accepted") / b["accepted"],
                              "wall": at("wall") / b["wall"]})
        same = min(a, key=lambda r: abs(math.log(r["rtol"] / 1e-6)))
        size[name] = {"all_bracketing_pairs": pairs, "same_rtol_1e-6": {
            "steps": same["accepted"] / b["accepted"], "wall": same["wall"] / b["wall"],
            "error_ratio": same["error"] / b["error"]}}
    # wall = F * factorizations + S * solves + J * JVPs (+ right-hand sides, not separable from S) + setup
    rows = arms["rodas5p-sparse"] + arms["w5"] + arms["w5-no-monitor"]
    X = np.array([[r["factorizations"], r["direct_solves"], r["jacobian_builds"], 1.0] for r in rows])
    y = np.array([r["wall"] for r in rows])
    w = 1 / y
    c, *_ = np.linalg.lstsq(X * w[:, None], y * w, rcond=None)
    size["fit_ms"] = {"factorization": c[0], "solve_and_rhs": c[1], "jacobian": c[2], "setup": c[3],
                      "F_over_S": c[0] / c[1], "max_rel_residual": float(np.max(np.abs(X @ c / y - 1)))}
    size["w5_wall_per_attempt_over_rodas5p_sparse_wall_per_step"] = [
        (x["wall"] / (x["accepted"] + x["rejected"])) / (z["wall"] / z["accepted"])
        for x, z in zip(arms["w5"], arms["rodas5p-sparse"])]
    out[f"{dim}D_{m}"] = size
(d / "UC_W1_POSTHOC.json").write_text(json.dumps(out, indent=1) + "\n")
for k, v in out.items():
    print(k)
    for name in ("w5", "w5-no-monitor"):
        print("  ", name, [(round(p["steps"], 2), round(p["wall"], 2)) for p in v[name]["all_bracketing_pairs"]],
              {a: round(x, 2) for a, x in v[name]["same_rtol_1e-6"].items()})
    print("  ", {a: round(x, 3) for a, x in v["fit_ms"].items()},
          [round(x, 2) for x in v["w5_wall_per_attempt_over_rodas5p_sparse_wall_per_step"]])
