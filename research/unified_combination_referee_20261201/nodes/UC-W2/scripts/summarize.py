#!/usr/bin/env python3
"""UC-W2 emulation gate, as fixed in PREREGISTRATION.md. Usage: summarize.py <e8.jsonl> <summary.json>"""
import json
import math
import sys

rows = [json.loads(x) for x in open(sys.argv[1])]
cases = {}
for r in rows:
    cases.setdefault((r["dimension"], r["m"], r["contrast"]), {}).setdefault(r["arm"], []).append(r)
out = {}
for (dim, m, k), arms in cases.items():
    for a in arms.values():
        a.sort(key=lambda r: -r["rtol"])
    base = min(arms["rodas5p"], key=lambda r: abs(math.log(r["rtol"] / 1e-6)))
    case = {"target_error": base["error"], "baseline_steps": base["accepted"],
            "a_range": [base["a_min"], base["a_max"]]}
    for name, a in arms.items():
        if name == "rodas5p":
            continue
        pairs = []
        for lo, hi in zip(a, a[1:]):
            if lo["completed"] and hi["completed"] and lo["error"] >= base["error"] >= hi["error"] > 0:
                s = math.log(lo["error"] / base["error"]) / math.log(lo["error"] / hi["error"]) \
                    if lo["error"] != hi["error"] else 0.0
                pairs.append(math.exp((1 - s) * math.log(lo["accepted"]) + s * math.log(hi["accepted"]))
                             / base["accepted"])
        same = min(a, key=lambda r: abs(math.log(r["rtol"] / 1e-6)))
        case[name] = {"step_ratio": pairs[-1] if pairs else None, "all_pairs": pairs,
                      "incomplete": [r["rtol"] for r in a if not r["completed"]],
                      "same_rtol_1e-6": [same["accepted"] / base["accepted"], same["rejected"],
                                         same["error"] / base["error"] if same["completed"] else None]}
    out[f"{dim}D_{m}_K{k}"] = case
gate = {c: out[c]["d6-mean"]["step_ratio"] for c in ("2D_48_K3", "3D_16_K3")}
ok = all(v is not None and v <= 1.5 for v in gate.values())
kill = any(v is None or v > 2.0 for v in gate.values())
res = {"gate_step_ratio": gate, "accept": ok, "kill": kill,
       "verdict": "PASS (emulation)" if ok else "FAIL", "cases": out}
json.dump(res, open(sys.argv[2], "w"), indent=1)
print(json.dumps({k: v for k, v in res.items() if k != "cases"}, indent=1))
for c, v in out.items():
    print(c, v["baseline_steps"], {n: (x["step_ratio"] and round(x["step_ratio"], 2), len(x["incomplete"]),
                                       [y and round(y, 2) for y in x["same_rtol_1e-6"]])
                                   for n, x in v.items() if isinstance(x, dict)})
