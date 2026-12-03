#!/usr/bin/env python3
"""Fault injection for measured-repeat acceptance and allocation/timing separation."""
import importlib.util
import json
from pathlib import Path
import sys
import tracemalloc
from types import SimpleNamespace

bench = Path(__file__).with_name("rdi_python_bench.py")
spec = importlib.util.spec_from_file_location("repaired_bench", bench)
b = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = b
spec.loader.exec_module(b)
b.RTOLS = [1e-6]
b.REPEATS = 1
b.WATCHDOG_STATE = None
refs = json.loads((b.V2_DIR / "REFERENCES.json").read_text())["cases"]
c = b.load_case("H01", refs)
original_solve = b.scipy.integrate.solve_ivp
checks = []

def check_mode(mode, allocation=False):
    flags = []
    counter = [0]
    def solve(*args, **kwargs):
        counter[0] += 1
        flags.append(tracemalloc.is_tracing())
        y, ts = c["ref_y"].T.copy(), c["times"].copy()
        success = True
        if counter[0] == 2:
            if mode == "variant":
                y[0, 1] += 1e-12
            elif mode == "bad_initial":
                y[0, 0] += 1e-3
            elif mode == "nonfinite":
                y[0, 1] = float("nan")
            elif mode == "clock":
                ts[-1] += 1e-3
            elif mode == "status":
                success = False
            elif mode == "exception":
                raise RuntimeError("injected repeat failure")
        if counter[0] == 3 and mode == "allocation_failure":
            raise RuntimeError("injected allocation audit failure")
        return SimpleNamespace(y=y, t=ts, success=success, nfev=7, njev=0, nlu=0)
    b.scipy.integrate.solve_ivp = solve
    b.ALLOC_AUDIT = allocation
    try:
        row = b.run_scipy_arm(c, "DOP853", "scipy_dop853", 8.0)[0]
    finally:
        b.scipy.integrate.solve_ivp = original_solve
    json.dumps(row, allow_nan=False)  # The complete record must cross the JSONL boundary.
    assert row["cold_wall_seconds"] is None
    assert row.get("work", {}).get("linear_iters") is None
    if mode in {"normal", "variant", "allocation_failure"}:
        assert row["status"] == "success", row
        assert row["timed_repeats_validated"]
        assert len(row["timed_samples"]) == 1
        for key in ("dense_error", "interior_dense_error", "endpoint_error"):
            assert row[key] == max(v[key] for v in row["repeat_validation"])
    else:
        assert row["status"] == "failed", (mode, row)
        assert row["timed_samples"] == [] and row["warm_wall_seconds"] is None
        assert row["timed_repeats_validated"] is False
        assert row["repeat_validation"][-1]["status"] != "success"
    if mode == "variant":
        assert len(row["trajectory_variants"]) == 1
        assert row["repeat_validation"][1]["trajectory_matches_primary"] is False
        assert row["dense_error"] > row["primary_dense_error"]
    if allocation:
        assert flags == [False, False, True], flags
        assert row["alloc_bytes"] is None
        if mode == "allocation_failure":
            assert row["allocation_status"] == "failed"
            assert row["peak_traced_bytes"] is None
        else:
            assert row["peak_traced_bytes"] is not None
    checks.append({"name": mode, "pass": True, "trace_flags": flags})

for mode in ("normal", "variant", "bad_initial", "nonfinite", "clock", "status", "exception", "allocation_failure"):
    check_mode(mode, mode in {"normal", "allocation_failure"})
report = {"schema": "RDI-python-measurement-contract-test-v1", "all_pass": True, "checks": checks}
out = Path(sys.argv[1])
if out.exists():
    raise SystemExit(f"Refusing to overwrite {out}")
out.write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report))
