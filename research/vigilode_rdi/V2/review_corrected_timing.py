#!/usr/bin/env python3
"""Read-only, independent final review of corrected RDI V2 timing artifacts.

Imports no production metric/selection/analysis functions. Prints one JSON
receipt, returns nonzero on any data or statistic disagreement, and writes no
repository files. Invoke after TIMING_SUMMARY.json is complete.
"""
import argparse
import collections
import gzip
import hashlib
import json
import math
import pathlib
import sys

import numpy as np


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def readlines(path):
    return [json.loads(x) for x in path.read_text().splitlines()]


def strict(c, p, target):
    if any(x.get("status") != "success" or x.get("metric_status") != "verified" for x in (c, p)):
        return False
    lo = min(c["error"] - c["reference_proxy"], p["error"] - p["reference_proxy"])
    hi = max(c["error"] + c["reference_proxy"], p["error"] + p["reference_proxy"])
    return lo > 0 and hi <= target and hi / lo <= 1.25 and max(c["reference_proxy"], p["reference_proxy"]) <= target / 100


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--repo", required=True)
    parser.add_argument("--core", type=int, default=0)
    args = parser.parse_args()
    root = pathlib.Path(args.repo).resolve()
    d = root / "research/vigilode_rdi/V2"
    pairs = {v["id"]: v for v in json.loads((d / "PAIRS.json").read_text())["pairs"]}
    cells = json.loads((d / "CELLS.json").read_text())["cells"]
    refs = json.loads((d / "REFERENCES.json").read_text())["cases"]
    calibration = {v["id"]: v for v in readlines(d / "METRICS.jsonl")}
    rows = readlines(d / "TIMING.jsonl")
    summary = json.loads((d / "TIMING_SUMMARY.json").read_text())
    problems = []
    rawcache = {}
    max_metric_delta = 0.0

    def issue(*values):
        problems.append(list(values))

    def numeric(label, got, expected):
        if not math.isclose(got, expected, rel_tol=1e-12, abs_tol=1e-30):
            issue(label, got, expected)

    def rawmetric(item):
        path = root / item["raw_path"]
        key = str(path)
        if key in rawcache:
            return rawcache[key]
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != item["raw_sha256"]:
            issue("raw_file_sha256", item["id"], key)
        value = json.loads(gzip.decompress(data))
        reference = refs[value["case"]]
        a, b = np.asarray(value["states"]), np.asarray(reference["states"])
        if a.shape != b.shape or not np.isfinite(a).all() or value["times"] != reference["times"] or value["final_t"] != reference["T"] or value["states"][0] != reference["initial"]:
            issue("physical_raw_observation", item["id"], key)
        errors = np.linalg.norm(a - b, axis=1) / np.maximum(np.linalg.norm(b, axis=1), 1e-30)
        trajectory = hashlib.sha256(json.dumps(value["states"], separators=(",", ":"), allow_nan=False).encode()).hexdigest()
        result = (float(errors.max()), float(errors[-1]), reference["reference_proxy"], trajectory)
        rawcache[key] = result
        return result

    if (d / "TIMING_REPLACEMENT.jsonl").exists() and (d / "TIMING_REPLACEMENT.jsonl").read_text().strip():
        issue("unexpected_replacement_in_corrected_uninterrupted_protocol")
    if summary["warmups"] != 3 or summary["blocks"] != 15 or summary["bootstrap_samples"] != 10000 or summary["seed"] != 20261203:
        issue("protocol_summary_mismatch")
    keys = {}
    positions = {}
    provenance = collections.Counter()
    for sequence, row in enumerate(rows):
        key = (row["pair_id"], row["phase"], row["block"], row["role"])
        if key in keys:
            issue("duplicate_timing_key", list(key))
        keys[key] = row
        positions[(row["pair_id"], row["phase"], row["block"], row["position"])] = sequence
        pair = pairs[row["pair_id"]]
        expected_role = ("candidate", "control")[row["position"] ^ (row["block"] % 2)]
        if row["role"] != expected_role:
            issue("alternating_pair_order", sequence)
        for name, expected in pair[row["role"]].items():
            if row.get(name) != expected:
                issue("timing_parameter_identity", sequence, name)
        if row.get("status") != "success":
            provenance["unsuccessful"] += 1
            continue
        if row.get("core") != args.core:
            issue("core_identity", sequence, row.get("core"))
        if row.get("metric_status") != "verified":
            issue("unverified_success", sequence)
        reference = refs[row["case"]]
        if row.get("times") != reference["times"] or row.get("final_t") != reference["T"]:
            issue("fresh_ledger_clock_or_final", sequence)
        if row["arm"] == "k1":
            observer = row.get("extra", {}).get("observation", {})
            if observer.get("integration_output_schedule") != [0., reference["T"]] or observer.get("native_observed_times") != [0., reference["T"]] or observer.get("native_final_t") != reference["T"]:
                issue("fresh_candidate_observer", sequence)
        if row.get("raw_path"):
            actual = rawmetric(row)
            provenance["retained_fresh_raw"] += 1
        elif row.get("calibration_trajectory_equal") is True:
            base = calibration[row["id"]]
            if row["trajectory_sha256"] != pair[row["role"] + "_trajectory_sha256"] or row["trajectory_sha256"] != base["trajectory_sha256"]:
                issue("calibration_trajectory_link", sequence)
            actual = rawmetric(base)
            provenance["exact_calibration_raw_link"] += 1
        else:
            provenance["unretained_inline_only"] += 1
            issue("unretained_successful_trajectory", sequence)
            continue
        for name, value in zip(("error", "endpoint_error", "reference_proxy"), actual[:3]):
            max_metric_delta = max(max_metric_delta, abs(row[name] - value))
            numeric("fresh_" + name, row[name], value)
        if row["trajectory_sha256"] != actual[3]:
            issue("actual_trajectory_sha256", sequence)

    pairlogs = {}
    incomplete = []
    for pid, pair in pairs.items():
        logs = []
        for phase, count in (("warmup", 3), ("timed", 15)):
            for block in range(count):
                first = positions.get((pid, phase, block, 0))
                second = positions.get((pid, phase, block, 1))
                if first is not None and second is not None and second != first + 1:
                    issue("nonconsecutive_paired_legs", pid, phase, block)
        for block in range(15):
            c = keys.get((pid, "timed", block, "candidate"))
            p = keys.get((pid, "timed", block, "control"))
            if c is not None and p is not None and all(strict(c, p, t) for t in pair["targets"]) and min(c.get("wall_seconds", 0), p.get("wall_seconds", 0)) > 0:
                logs.append(math.log(c["wall_seconds"] / p["wall_seconds"]))
        warmups = sum(keys.get((pid, "warmup", block, role), {}).get("status") == "success" for block in range(3) for role in ("candidate", "control"))
        if len(logs) == 15 and warmups == 6:
            pairlogs[pid] = np.asarray(logs)
            reported = summary["pair_results"][pid]
            if reported["status"] != "complete":
                issue("pair_completion", pid)
            if reported.get("log_ratios") != logs:
                issue("pair_log_ratios", pid)
            numeric("pair_median_ratio", reported["median_ratio"], math.exp(float(np.median(logs))))
        else:
            incomplete.append(pid)
    if set(incomplete) != set(summary["incomplete_pairs"]):
        issue("incomplete_pair_inventory")

    rng = np.random.default_rng(20261203)
    stats = {(v["cohort"], v["control"]): v for v in summary["statistics"]}
    independently_recomputed = []
    for cohort in ("new", "historical"):
        for arm in sorted({v["control"] for v in cells}):
            used = [v for v in cells if v["cohort"] == cohort and v["control"] == arm and v.get("pair_id") in pairlogs]
            reported = stats[cohort, arm]
            if not used:
                if reported["cells"] != 0:
                    issue("empty_statistic", cohort, arm)
                continue
            groups = collections.defaultdict(list)
            for v in used:
                groups[v["case"]].append(v["pair_id"])
            names = sorted(groups)
            cellratios = [math.exp(float(np.median(pairlogs[v["pair_id"]]))) for v in used]
            case_logs = [np.mean([np.median(pairlogs[pid]) for pid in groups[cid]]) for cid in names]
            estimate = float(np.exp(np.mean(case_logs)))
            numeric("case_balanced_geomean", reported["case_weighted_geomean_ratio"], estimate)
            numeric("worst_harm", reported["worst_harm"], max(cellratios))
            numeric("median_cell_ratio", reported["median_cell_ratio"], float(np.median(cellratios)))
            if reported["cells"] != len(used) or reported["cases"] != len(names) or reported["denominator"] != 30 or reported["case_denominator"] != 10:
                issue("coverage_denominators", cohort, arm)
            draws = rng.integers(0, len(names), size=(10000, len(names)))
            boot = np.zeros(10000)
            for slot in range(len(names)):
                for index, cid in enumerate(names):
                    selected = np.flatnonzero(draws[:, slot] == index)
                    if not len(selected):
                        continue
                    term = np.zeros(len(selected))
                    for pid, multiplicity in sorted(collections.Counter(groups[cid]).items()):
                        samples = rng.integers(0, 15, size=(len(selected), 15))
                        term += multiplicity * np.median(pairlogs[pid][samples], axis=1) / len(groups[cid])
                    boot[selected] += term / len(names)
            ci = np.quantile(np.exp(boot), [.025, .975])
            for got, expected in zip(reported["hierarchical_bootstrap_95_ci"], ci):
                numeric("hierarchical_bootstrap_interval", got, float(expected))
            case_medians = [float(np.median([np.exp(np.median(pairlogs[pid])) for pid in groups[cid]])) for cid in names]
            reported_cases = {v["case"]: v for v in reported["case_medians"]}
            for cid, case_median in zip(names, case_medians):
                numeric("individual_case_median", reported_cases[cid]["median_ratio"], case_median)
            numeric("median_of_case_medians", reported["median_of_case_median_ratios"], float(np.median(case_medians)))
            independently_recomputed.append({"cohort": cohort, "control": arm, "cells": len(used), "cases": len(names), "case_weighted_geomean_ratio": estimate, "bootstrap_95_ci": ci.tolist(), "worst_harm": max(cellratios)})

    output = {
        "decision": "VERIFIED_CORRECTED_TIMING_ARITHMETIC_AND_PROVENANCE" if not problems else "REVIEW_FINDINGS",
        "timing_rows": len(rows), "planned_timing_rows": len(pairs) * 36,
        "pairs": len(pairs), "complete_pairs": len(pairlogs), "incomplete_pairs": incomplete,
        "provenance": dict(provenance), "unique_full_raw_files_checked": len(rawcache),
        "maximum_fresh_metric_recompute_absolute_difference": max_metric_delta,
        "statistic_strata_recomputed": len(independently_recomputed),
        "statistics": independently_recomputed, "problems": problems,
        "artifact_hashes": {name: digest(d / name) for name in ("TIMING.jsonl", "TIMING_SUMMARY.json", "PAIRS.json", "CELLS.json", "METRICS.jsonl")},
        "scope": "Conditional finite matched-cohort arithmetic only; busy-host measurements do not establish a universal speed claim or original G0 qualification."
    }
    print(json.dumps(output, indent=2))
    return bool(problems)


if __name__ == "__main__":
    sys.exit(main())
