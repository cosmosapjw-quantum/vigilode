"""One bounded development sweep and audited minimum observed JVP per error target."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "tools/autosim_vigilode"))
from autosim_vigilode.binding import check_response, expected_cells
from autosim_vigilode.canonicalize import sha256_obj
from autosim_vigilode.grammar import seed_candidates
from autosim_vigilode.native_runner import (
    build_eval_request, evaluate_candidate_full, file_sha256, suite_digest,
)

FAMILIES = ["F01_G3FrgHybrid", "G3CurrentW", "FrgCurrentW", "F05_Portfolio"]
RTOLS = [1e-4, 1e-6, 1e-8, 1e-10]
TARGETS = [1e-6, 1e-8, 1e-10]
SEEDS = {seed.stage_family: seed.to_dict() for seed in seed_candidates()}
CASES = sorted({key for key, _, _ in expected_cells(FAMILIES[0], RTOLS)})


def select(rows, target):
    safe = [r for r in rows if r["success"] and not r["false_success"]
            and r["endpoint_error"] <= min(target, 25 * r["rtol"])
            and r["invariant_drift"] <= 1e-11 and r["positivity_violation"] <= 1e-12]
    if not safe:
        return None
    best = min(safe, key=lambda r: (r["jvp_calls"], r["endpoint_error"], r["rtol"]))
    return {k: best[k] for k in ("jvp_calls", "rtol", "endpoint_error", "rhs_calls", "pc_apps")}


def reduce_runs(runs, digest):
    if not isinstance(digest, str) or len(digest) != 64 or any(x not in "0123456789abcdef" for x in digest):
        raise ValueError("invalid binary digest")
    if set(runs) != set(FAMILIES):
        raise ValueError("incomplete family matrix")
    result = {}
    for family in FAMILIES:
        run = runs[family]
        spec = SEEDS[family]
        req = build_eval_request(spec, RTOLS)
        if run["binary_sha"] != digest or run["suite_sha"] != suite_digest(spec, RTOLS):
            raise ValueError("changed binary or suite")
        if run["disposition"] not in ("ADMITTED", "NUMERICAL_FAILURE", "FALSE_SUCCESS_REJECTED"):
            raise RuntimeError((family, run["disposition"], str(run["raw"])[:300]))
        raw = run["raw"]
        check_response(req, raw)
        if (not run["native_launched"] or raw["binary_sha"] != digest
                or raw["suite_sha"] != run["suite_sha"]
                or raw["request_sha"] != sha256_obj({k: v for k, v in req.items() if k != "candidate_id"})):
            raise ValueError("native evidence mismatch")
        rows = raw["cases"]
        for row in rows:
            if row["jvp_calls"] < (2 if family == "F05_Portfolio" else 1) and row["success"]:
                raise ValueError("missing work")
        by_target = {}
        for target in TARGETS:
            values = {case: select([r for r in rows if r["case_id"] == case], target)
                      for case in CASES}
            hit = sum(v is not None for v in values.values())
            total = sum(v["jvp_calls"] for v in values.values()) if hit == len(CASES) else None
            by_target[str(target)] = {"hit": hit, "sum_jvp_if_complete": total, "cells": values}
        result[family] = {"disposition": run["disposition"],
                          "failed_rows": sum(not r["success"] or r["false_success"] for r in rows),
                          "targets": by_target}
    return result


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--verify", type=Path)
    args = parser.parse_args()
    if args.verify:
        record = json.loads(args.verify.read_text())
        summary = reduce_runs(record["runs"], record["binary_sha"])
        if summary != record["summary"]:
            raise ValueError("mismatched summary")
    else:
        if not args.binary or not args.out:
            parser.error("supply --binary and --out")
        os.environ.update(RAYON_NUM_THREADS="1", OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1")
        bench = args.binary.resolve(strict=True)
        digest = file_sha256(bench)
        base = subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
        rustc = subprocess.check_output(["rustc", "-V"], text=True).strip()
        def execute(family):
            print("running", family, flush=True)
            return evaluate_candidate_full(
                SEEDS[family], bench_bin=bench, evaluator_version="v3_fixed_suite",
                execution_route="dev_precision", source_sha=base, rustc_version=rustc,
                timeout_s=300, rtols=RTOLS, cpu_id="unpinned",
            )
        with ThreadPoolExecutor(max_workers=2) as pool:
            runs = dict(zip(FAMILIES, pool.map(execute, FAMILIES)))
        record = {"binary_sha": digest, "timing_authority": "diagnostic_only", "runs": runs}
        try:
            if digest != file_sha256(bench):
                raise RuntimeError("binary changed")
            summary = reduce_runs(runs, digest)
            record["summary"] = summary
        finally:
            with args.out.open("x") as stream:
                json.dump(record, stream, indent=2, sort_keys=True, allow_nan=False)
                stream.write("\n")
    for family, row in summary.items():
        print(family, row["disposition"], row["failed_rows"],
              [(target, val["hit"], val["sum_jvp_if_complete"]) for target, val in row["targets"].items()])


if __name__ == "__main__":
    main()
