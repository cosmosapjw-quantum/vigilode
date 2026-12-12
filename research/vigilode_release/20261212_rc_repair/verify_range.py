#!/usr/bin/env python3
"""Check the new development results independently of the original snapshots."""
import csv
import hashlib
import json
import math
import re
import sys
from collections import Counter
from pathlib import Path


def require(ok, why):
    if not ok:
        raise ValueError(why)


def load(root, arm, profile, name):
    path = root / arm / f"{profile}-{name}" if name == "mass_range_regression" else (
        root / "live" / arm / f"{profile}-{name}"
    )
    receipt = json.loads((path / "receipt.json").read_text())
    for filename in ("stdout", "stderr", "resources"):
        require(hashlib.sha256((path / filename).read_bytes()).hexdigest() ==
                receipt[f"{filename}_sha256"], f"incorrect {filename}: {path}")
    build_name = f"{profile}-build"
    build = path.parent / build_name / "receipt.json"
    build_receipt = json.loads(build.read_text())
    expected = next(x for x in build_receipt["artifacts"]
                    if x["name"] == name and x["executable"] == receipt["argv"][0])
    require(expected["sha256"][receipt["argv"][0]] == receipt["executable_sha256"],
            f"incorrect binary for {name}")
    for field in ("commit", "tree", "manifest_sha256"):
        require(receipt[field] == build_receipt[field], f"{field} does not match build receipt")
    return path, receipt


def inspect(root, arm, profile):
    path, receipt = load(root, arm, profile, "rc_repair_range")
    require(receipt["exit_code"] == 0, receipt)
    counts = Counter()
    keys = set()
    for row in csv.DictReader((path / "stdout").open()):
        n, form, exp, mode = int(row["n"]), row["form"], int(row["exp"]), row["mode"]
        key = (n, form, exp, mode)
        require(key not in keys, key)
        keys.add(key)
        extreme = exp == (1010 if form == "diag" else 1005) and mode != "seq"
        success, reached = row["success"] == "true", row["reached"] == "true"
        err = float(row["max_abs_err"])
        require(math.isfinite(err) and success == reached, row)
        require(row["driver"] != "Err", row)
        if not extreme:
            require(success and err <= 1e-12, row)
            counts["controls"] += 1
        elif success and err > 1e-12:
            counts["false_success"] += 1
        elif success:
            counts["extreme_recovered"] += 1
        else:
            require(err <= 1e-12, row)
            counts["extreme_rejected"] += 1
    require(keys == {(n, form, exp, mode) for n in (64, 65, 180)
                     for form, extreme in (("diag", 1010), ("block", 1005))
                     for exp in (0, 1004, extreme) for mode in ("end", "off", "wf", "seq")},
            "range cells differ from development contract")
    require(counts["controls"] == 54, counts)
    if arm != "scaling":
        test_path, test = load(root, arm, profile, "mass_range_regression")
        expected_code = 101 if arm == "base" else 0
        require(test["exit_code"] == expected_code, test)
        expected_result = "0 passed; 4 failed" if arm == "base" else "4 passed; 0 failed"
        require(expected_result in (test_path / "stdout").read_text(), test_path)
    path, receipt = load(root, arm, profile, "rc_repair_path")
    require(receipt["exit_code"] == 0, receipt)
    rows = list(csv.DictReader((path / "stdout").open()))
    require({(r["jac"], r["mode"], float(r["rtol"])) for r in rows} ==
            {(j, m, t) for j in ("dense", "band", "fd", "band_fd", "sparse_band")
             for m in ("end", "off", "wf") for t in (1e-4, 1e-6, 1e-8)}
            and len(rows) == 45, "DAE cells differ from development contract")
    require(all(r["alias_bits"] == "true" and all(math.isfinite(float(r[f]))
                for f in ("end_err", "max_err", "constraint")) for r in rows), "DAE API/accuracy")
    alloc = {}
    for line in (path / "stderr").read_text().splitlines():
        match = re.fullmatch(r"allocation n=(\d+) band=(\w+) visits=(\d+) min_requests=(\d+) "
                             r"min_bytes=(\d+) err=.+", line)
        if match:
            n, band, visits, requests, size = match.groups()
            alloc[f"{n}:{band}"] = list(map(int, (visits, requests, size)))
    require(len(alloc) == 6, alloc)
    return dict(counts), alloc


def details(root, arm, profile):
    path, receipt = load(root, arm, profile, "rc_repair_details")
    require(receipt["exit_code"] == 0, receipt)
    rows = [json.loads(line) for line in (path / "stdout").read_text().splitlines()]
    direct = [r for r in rows if r["kind"] == "direct"]
    public = [r for r in rows if r["kind"] == "public"]
    require(len(direct) == 6 and len(public) == 36, "missing direct or public rows")
    for row in direct:
        d = row["result"]
        require(row["all_input_finite"] and row["assembled_finite"] == row["block"]
                and not row["analytic_lu_pivot_finite"], row)
        require(d["normal_refactor_k"] == ([0.0, 1.0] if row["block"] else [1.0, 1.0]), row)
        if arm == "guard":
            require(all(d[key] is not None for key in ("factor_error", "solve_error",
                "zero_pivot_error", "after_zero_error", "after_tiny_error")), row)
            if row["n"] > 64:
                require(("invalid mass LU" if row["block"] else "overflow during assembly")
                        in d["factor_error"], row)
        if arm == "scaling":
            require(d["factor_error"] is None and d["solve_error"] is None
                    and d["normalized_true_residual"] < 1e-12
                    and d["tiny_rhs_error"] is not None and d["after_tiny_error"] is not None, row)
    keys = {(r["n"], r["block"], r["mode"], r["explicit"]) for r in public}
    require(keys == {(n, b, m, api) for n in (64, 65, 180) for b in (False, True)
                     for m in ("endpoint", "off", "wf") for api in (False, True)}, keys)
    for row in public:
        require(row["success"] == (row["actual_t"] == row["target"]), row)
        if arm == "guard":
            require(not row["success"] and row["last_state_error"] < 1e-12 and row["attempts"] == 8
                    and row["stop"]["last_failure"] == "linear-solve"
                    and row["counters"]["direct_factorizations"] == 8
                    and row["counters"]["direct_solve_calls"] == 0, row)
    return {"public": len(public), "direct": len(direct),
            "target_accuracy": sum(r["success"] and r["last_state_error"] < 1e-12 for r in public),
            "worst_direct_residual": max((r["result"]["normalized_true_residual"]
                                         for r in direct if r["result"]["normalized_true_residual"] is not None),
                                        default=None)}


def scaled_dae(root, arm, profile):
    path, receipt = load(root, arm, profile, "rc_repair_scaled_dae")
    require(receipt["exit_code"] == 0, receipt)
    rows = [json.loads(line) for line in (path / "stdout").read_text().splitlines()]
    require(len(rows) == 9 and {(r["exponent"], r["mode"]) for r in rows} ==
            {(e, m) for e in (0, 1008, 1023) for m in ("end", "off", "wf")}, "DAE scale cells")
    counts = Counter()
    for row in rows:
        require(row["success"] == (row["actual_t"] == row["target"]), row)
        require(math.isfinite(row["error"]) and math.isfinite(row["constraint"]), row)
        if row["success"]:
            counts["accurate" if row["error"] <= 1e-12 and row["constraint"] <= 1e-12
                   else "false_success"] += 1
        else:
            require(row["error"] <= 1e-12 and row["stop"]["last_failure"] == "linear-solve", row)
            counts["rejected"] += 1
    expected = {"base": {"accurate": 3, "false_success": 6},
                "guard": {"accurate": 3, "rejected": 6},
                "scaling": {"accurate": 6, "rejected": 3}}
    require(dict(counts) == expected[arm], (arm, profile, counts))
    return dict(counts)


def main():
    root = Path(sys.argv[1])
    result = {}
    for profile in ("dev", "measurement"):
        for arm, expected in (("base", (12, 6, 0)), ("guard", (0, 18, 0)), ("scaling", (0, 0, 18))):
            counts, alloc = inspect(root, arm, profile)
            measured = tuple(counts.get(k, 0) for k in ("false_success", "extreme_rejected",
                                                       "extreme_recovered"))
            require(measured == expected, (arm, profile, counts))
            result[f"{arm}:{profile}"] = {"range": counts, "callback_alloc": alloc,
                "details": details(root, arm, profile), "scaled_dae": scaled_dae(root, arm, profile)}
        base, _ = load(root, "base", profile, "rc_repair_path")
        for arm in ("guard", "scaling"):
            candidate, _ = load(root, arm, profile, "rc_repair_path")
            require((base / "stdout").read_bytes() == (candidate / "stdout").read_bytes(),
                    f"{arm} changed DAE observations ({profile})")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
