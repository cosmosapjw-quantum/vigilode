"""Compare all required one-step channels from the existing drivers and H1 interpreter."""
import argparse
import hashlib
import json
import math
from pathlib import Path

HERE = Path(__file__).resolve().parent
METHODS = {"DOPRI5": (7, "stages"), "RODAS5P": (8, "stages_u"),
           "ARK43": (6, "stages_e", "stages_i")}
CASES = {"noncommuting", "nonlinear", "zero_f", "zero_g", "scalar"}
TOL = 2e-11  # scaled by 1+maximum absolute control component, before comparison


def flattened(obj, shape):
    if not shape:
        if not isinstance(obj, (int, float)) or not math.isfinite(obj):
            raise ValueError("invalid numerical component")
        return [obj]
    if not isinstance(obj, list) or len(obj) != shape[0]:
        raise ValueError(f"expected shape {shape}")
    return [x for item in obj for x in flattened(item, shape[1:])]


def index(rows):
    expected = {(m, f) for m in METHODS for f in CASES}
    result = {(r["method"], r["fixture"]): r for r in rows}
    if len(rows) != len(expected) or set(result) != expected:
        raise ValueError("incomplete or duplicated fixture/method")
    return result


def compare(native_path, controls_path):
    payload = json.loads(native_path.read_bytes())
    candidate = index(payload["rows"])
    controls = index(json.loads(controls_path.read_bytes())["rows"])
    records = []
    for (method, fixture), baseline in sorted(controls.items()):
        n, *stage_keys = METHODS[method]
        estimate = candidate[(method, fixture)]
        metrics = {}
        full = {k: (2,) for k in ("main", "embedded", "error", "dense_half")}
        full.update({k: (n, 2) for k in ["stage_states", *stage_keys]})
        for k, shape in full.items():
            tested = flattened(estimate[k], shape)
            reference = flattened(baseline[k], shape)
            err = max(abs(x - y) for x, y in zip(tested, reference, strict=True))
            scaled = err / (1 + max(map(abs, reference)))
            if scaled > TOL:
                raise ValueError(f"{method} {fixture} {k} scaled error {scaled}")
            metrics[k] = {"absmax": err, "scaled": scaled}
        if method in {"RODAS5P", "ARK43"}:
            # The drivers report the 2-component WRMS for atol=rtol=1.
            y0 = [1., 2.]
            wrms = math.sqrt(sum((a / (1 + max(abs(b), abs(c))))**2 for a,b,c
                                 in zip(estimate["error"], y0, estimate["main"], strict=True)) / 2)
            wrms_gap = abs(wrms - baseline["wrms"])
            if wrms_gap > TOL:
                raise ValueError(f"{method} {fixture} native WRMS discrepancy {wrms_gap}")
            metrics["native_wrms"] = {"absmax": wrms_gap}
        records.append({"method": method, "fixture": fixture, "channels": metrics,
                        "native_work": baseline["work"]})
    maxima = {m: max(v["absmax"] for row in records if row["method"] == m
                      for v in row["channels"].values()) for m in METHODS}
    return {"status": "PASS_SCOPED", "criterion": "maxabs(diff)/(1+maxabs(control)) <= threshold, native WRMS absolute",
            "threshold": TOL, "max_abs_by_method": maxima, "rows": records,
            "native_trace_source": "DOPRI stages re-evaluated on native callback states. RODAS raw U exposed by stage(i). ARK E/I and embedded vector reconstructed from observed stage states and constant G; native WRMS independently exposed and checked. All native main and dense_half come directly from driver or official dense APIs.",
            "sha256": {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in [native_path, controls_path]}}


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--native", type=Path, default=HERE / "NATIVE.json")
    ap.add_argument("--controls", type=Path, default=HERE / "NATIVE_CONTROLS.json")
    ap.add_argument("--out", type=Path, default=HERE / "NATIVE_CONTROL_COMPARISON.json")
    args = ap.parse_args()
    result = compare(args.native, args.controls)
    args.out.write_text(json.dumps(result, indent=2, allow_nan=False) + "\n")
    print(result["status"], len(result["rows"]), result["max_abs_by_method"])
