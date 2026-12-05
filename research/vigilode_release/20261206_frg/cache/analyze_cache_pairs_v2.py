"""Admit one exact frozen five-block campaign, then compare native observations.

--plan and --campaign are mandatory. Every raw/binary/receipt/manifest input is
hash-bound before use. A synthetic admission check is not an actual campaign.
"""
from pathlib import Path
import argparse
import hashlib
import itertools
import json
import math
import re
import statistics
import struct

AXES = {"routes": ["C2", "C3"], "dimension": [32, 128],
        "interior_queries": [0, 1, 16], "quintic_lift": [False, True],
        "workspace_reused": [False, True]}
ORDERS = ["AB", "BA", "AB", "BA", "AB"]
KEYS = ("route", "dimension", "interior_queries", "lifted", "iteration", "workspace_reused")
EXACT = ("complete", "final_time_bits", "final_state_bits", "requested_times_bits",
         "sample_bits", "work_counters_debug", "stats",
         "max_absolute_error_named_riccati_reference")
MODEL = "y_i'=-lambda_i*y_i-0.1*y_i^2; lambda_i=4+0.25*(i mod 13)"
H = 1.0 / 32.0


class AdmissionError(Exception):
    def __init__(self, code, detail):
        super().__init__(detail)
        self.code, self.detail = code, detail


def require(condition, code, detail):
    if not condition:
        raise AdmissionError(code, detail)


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def read(path):
    try:
        return json.loads(Path(path).read_text())
    except (OSError, ValueError) as exc:
        raise AdmissionError("INPUT_READ_FAILURE", f"{path}: {exc}") from exc


def bind(path, expected, ledger, kind):
    require(isinstance(expected, str) and re.fullmatch(r"[0-9a-f]{64}", expected) is not None,
            "INVALID_SHA256", f"{kind}: malformed expected digest")
    try:
        actual = digest(path)
    except OSError as exc:
        raise AdmissionError("INPUT_READ_FAILURE", f"{kind}: {path}: {exc}") from exc
    require(actual == expected, "INPUT_SHA256_MISMATCH", f"{kind}: {path}")
    ledger.append({"kind": kind, "path": str(Path(path).resolve()), "sha256": actual})


def contained(root, path, kind):
    require(isinstance(path, str) and bool(path), "INVALID_PATH", kind)
    resolved = (root / path).resolve()
    require(resolved.is_relative_to(root), "PATH_ESCAPES_ROOT", f"{kind}: {path}")
    return resolved


def bits(value):
    return struct.unpack(">Q", struct.pack(">d", value))[0]


def finite_bits(values, length):
    return (isinstance(values, list) and len(values) == length
            and all(type(v) is int and 0 <= v < 2**64
                    and v & 0x7ff0000000000000 != 0x7ff0000000000000 for v in values))


def expected_keys(iterations):
    return set(itertools.product(["C2", "C3"], [32, 128], [0, 1, 16],
                                 [False, True], range(iterations), [False, True]))


def validate_plan(plan):
    require(plan.get("schema") == "vigilode.frg.completed-cache.paired-plan.v1",
            "PLAN_SCHEMA_MISMATCH", "expected the frozen completed-cache plan")
    checks = {"frozen_before_first_native_timing": True, "axes": AXES,
              "blocks": ORDERS, "technical_iterations_per_cell": 3,
              "independent_blocks": 5, "warmups_per_binary": 1,
              "allocation_separate_binary": True, "allocation_iterations": 1,
              "global_run_budget_seconds": 300, "per_process_budget_seconds": 20,
              "claim_authority": "diagnostic_only"}
    for key, value in checks.items():
        require(plan.get(key) == value, "FROZEN_PLAN_MISMATCH", key)
    adaptive = {"h": "1/32", "rtol": 1, "atol": 1, "initial_step": "1/32",
                "min_step": "1/32", "max_step": "1/32", "max_attempts": 4}
    require(plan.get("adaptive") == adaptive, "FROZEN_PLAN_MISMATCH", "adaptive")


def validate_raw(data, run, iterations):
    label = run["label"]
    require(data.get("schema") == "vigilode.frg-dense-cache-probe.v1",
            "RAW_SCHEMA_MISMATCH", label)
    require(data.get("label") == label, "RAW_LABEL_MISMATCH", label)
    require(data.get("allocator_instrumented") is run["allocator_instrumented"],
            "RAW_ALLOCATOR_MISMATCH", label)
    require(type(data.get("iterations")) is int and data["iterations"] == iterations,
            "RAW_ITERATION_MISMATCH", label)
    require(data.get("all_complete") is True, "ARM_INCOMPLETE", label)
    require(data.get("model") == MODEL, "RAW_MODEL_MISMATCH", label)
    records = data.get("records")
    require(isinstance(records, list), "RECORDS_NOT_ARRAY", label)
    require(bool(records), "EMPTY_RECORDS", label)
    rows = {}
    for row in records:
        require(isinstance(row, dict), "INVALID_RECORD", label)
        require(all(k in row for k in KEYS), "MISSING_CASE_KEY", label)
        key = tuple(row[k] for k in KEYS)
        require(type(key[0]) is str and all(type(key[i]) is int for i in [1, 2, 4])
                and all(type(key[i]) is bool for i in [3, 5]), "INVALID_CASE_KEY_TYPES", label)
        require(key not in rows, "DUPLICATE_RECORD_KEY", f"{label}: {key}")
        rows[key] = row
    expected = expected_keys(iterations)
    missing, extra = expected - set(rows), set(rows) - expected
    require(not extra, "EXTRA_GRID_ROWS", f"{label}: {sorted(extra)}")
    require(not missing, "MISSING_GRID_ROWS", f"{label}: {len(missing)} missing; {sorted(missing)}")
    require(len(records) == run.get("records") == len(expected),
            "RECEIPT_RECORD_COUNT_MISMATCH", label)
    for key, row in rows.items():
        _, n, m, _, _, reuse = key
        require(row.get("complete") is True, "INDIVIDUAL_RECORD_INCOMPLETE", f"{label}: {key}")
        require(row.get("final_time_bits") == bits(H), "FINAL_TIME_MISMATCH", f"{label}: {key}")
        require(finite_bits(row.get("final_state_bits"), n), "INVALID_FINAL_VECTOR", f"{label}: {key}")
        requested = [bits(H * i / (m + 1)) for i in range(m + 2)]
        require(row.get("requested_times_bits") == requested, "QUERY_GRID_MISMATCH", f"{label}: {key}")
        samples = row.get("sample_bits")
        require(isinstance(samples, list) and len(samples) == m + 2
                and all(finite_bits(sample, n) for sample in samples),
                "INVALID_SAMPLE_SHAPE_OR_BITS", f"{label}: {key}")
        require(samples[-1] == row["final_state_bits"], "FINAL_SAMPLE_MISMATCH", f"{label}: {key}")
        require(isinstance(row.get("work_counters_debug"), str) and bool(row["work_counters_debug"])
                and isinstance(row.get("stats"), dict) and bool(row["stats"]),
                "MISSING_WORK_EVIDENCE", f"{label}: {key}")
        error = row.get("max_absolute_error_named_riccati_reference")
        require(type(error) in [int, float] and math.isfinite(error) and error >= 0,
                "INVALID_REFERENCE_ERROR", f"{label}: {key}")
        for metric in ["integration_output_ns", "solver_setup_plus_integration_output_ns"]:
            require(type(row.get(metric)) is int and row[metric] > 0,
                    "NONPOSITIVE_OR_INVALID_TIMING", f"{label}: {key}: {metric}")
        require(type(row.get("solver_setup_ns")) is int and row["solver_setup_ns"] >= 0
                and row["solver_setup_plus_integration_output_ns"] == row["solver_setup_ns"] + row["integration_output_ns"]
                and (not reuse or row["solver_setup_ns"] == 0),
                "INCONSISTENT_CLOCK_ACCOUNTING", f"{label}: {key}")
    return rows


def admit(root, plan_path, campaign_path):
    plan, campaign = read(plan_path), read(campaign_path)
    validate_plan(plan)
    ledger = [{"kind": "campaign_receipt", "path": str(campaign_path.resolve()), "sha256": digest(campaign_path)}]
    require(campaign.get("schema") == "vigilode.cache-five-block-campaign.v1",
            "CAMPAIGN_SCHEMA_MISMATCH", "campaign")
    bind(plan_path, campaign.get("plan_sha256"), ledger, "frozen_plan")
    require(campaign.get("status") == "COMPLETE" and campaign.get("scope") == "diagnostic_only",
            "CAMPAIGN_INCOMPLETE", "campaign status/scope")
    require(campaign.get("whole_campaign_budget_seconds") == 300
            and type(campaign.get("total_wall_seconds")) in [int, float]
            and 0 <= campaign["total_wall_seconds"] <= 300,
            "CAMPAIGN_BUDGET_VIOLATION", "campaign")
    identity = campaign.get("binary_identity")
    names = {"baseline", "candidate", "baseline_alloc", "candidate_alloc"}
    require(isinstance(identity, dict) and set(identity) == names,
            "BINARY_IDENTITY_SET_MISMATCH", "four exact binary identities required")
    binaries = {}
    for name in sorted(names):
        entry = identity[name]
        require(isinstance(entry, dict), "INVALID_BINARY_IDENTITY", name)
        binary = Path(entry.get("path", "")).resolve()
        bind(binary, entry.get("sha256"), ledger, f"binary:{name}")
        require(binary.stat().st_size == entry.get("bytes"), "BINARY_SIZE_MISMATCH", name)
        receipt_path = contained(root, entry.get("build_receipt"), f"build receipt:{name}")
        bind(receipt_path, entry.get("build_receipt_sha256"), ledger, f"build receipt:{name}")
        receipt = read(receipt_path)
        require(receipt.get("exit_code") == 0 and receipt.get("timed_out") is False
                and receipt.get("source_changed_during_run") == [], "BUILD_NOT_CLEANLY_COMPLETED", name)
        require(receipt.get("source_manifest_sha256") == entry.get("source_manifest_sha256"),
                "BUILD_SOURCE_IDENTITY_MISMATCH", name)
        manifest = contained(root, receipt.get("source_manifest"), f"source manifest:{name}")
        bind(manifest, entry.get("source_manifest_sha256"), ledger, f"source manifest:{name}")
        binaries[name] = binary
    require(len({p.resolve() for p in binaries.values()}) == 4
            and len({identity[n]["sha256"] for n in names}) == 4,
            "DUPLICATE_BINARY_ARM", "baseline/candidate/allocation binaries must have distinct identities")
    sequence = [("warmup_" + arm, arm, 1, False) for arm in ["baseline", "candidate"]]
    for block, order in enumerate(ORDERS, 1):
        for letter in order:
            arm = "baseline" if letter == "A" else "candidate"
            sequence.append((f"block{block:02d}_" + arm, arm, 3, False))
    sequence += [("allocation_" + arm, arm, 1, True) for arm in ["baseline", "candidate"]]
    runs = campaign.get("runs")
    require(isinstance(runs, list) and len(runs) == 14, "RUN_COUNT_MISMATCH", "exactly 14 frozen runs required")
    paths, hashes, inodes = set(), set(), set()
    validated = []
    for run, (label, arm, iterations, alloc) in zip(runs, sequence):
        require(isinstance(run, dict) and run.get("label") == label and run.get("arm") == arm
                and run.get("allocator_instrumented") is alloc,
                "RUN_SEQUENCE_MISMATCH", label)
        require(run.get("exit_code") == 0 and run.get("timed_out") is False
                and run.get("all_complete") is True, "RUN_DID_NOT_COMPLETE", label)
        wall = run.get("process_wall_seconds")
        require(type(wall) in [int, float] and math.isfinite(wall) and 0 <= wall <= 20,
                "RUN_BUDGET_VIOLATION", label)
        path = contained(root, run.get("output"), f"raw:{label}")
        require(path not in paths, "DUPLICATE_ARM_PATH", f"{label}: {path}")
        paths.add(path)
        require(run.get("output_sha256") not in hashes, "DUPLICATE_ARM_CONTENT", label)
        hashes.add(run.get("output_sha256"))
        bind(path, run.get("output_sha256"), ledger, f"raw:{label}")
        stat = path.stat(); inode = (stat.st_dev, stat.st_ino)
        require(inode not in inodes, "DUPLICATE_ARM_FILE", label)
        inodes.add(inode)
        require(stat.st_size == run.get("output_bytes"), "RAW_SIZE_MISMATCH", label)
        binary = binaries[arm + ("_alloc" if alloc else "")]
        expected_argv = [str(binary), "--label", label, "--iterations", str(iterations), "--out", str(path)]
        require(run.get("argv") == expected_argv, "RUN_ARGV_BINDING_MISMATCH", label)
        validated.append((run, iterations, path))
    admitted = {run["label"]: validate_raw(read(path), run, iterations)
                for run, iterations, path in validated}
    return admitted, ledger


def compare(admitted):
    failures, groups, blocks = [], {}, []
    for block in range(1, 6):
        a, b = admitted[f"block{block:02d}_baseline"], admitted[f"block{block:02d}_candidate"]
        technical = {}
        for key in sorted(a):
            x, y = a[key], b[key]
            for field in EXACT:
                if x[field] != y[field]:
                    failures.append({"block": block, "case": list(key), "field": field})
            case = key[:4] + (key[5],)
            metric = "integration_output_ns" if key[5] else "solver_setup_plus_integration_output_ns"
            technical.setdefault(case, []).append(math.log(x[metric] / y[metric]))
        medians = []
        for case, logs in sorted(technical.items()):
            delta = statistics.median(logs)
            groups.setdefault(case, []).append(delta)
            medians.append({"case": list(case), "technical_repetitions": len(logs),
                            "paired_log_ratios": logs, "block_median_log_ratio": delta})
        blocks.append({"block": block, "case_observations": medians})
    summary = [{"case": list(k), "independent_blocks": len(v),
                "speed_ratio_exp_median_block_log": math.exp(statistics.median(v)),
                "min_block_speed_ratio": math.exp(min(v)), "max_block_speed_ratio": math.exp(max(v))}
               for k, v in sorted(groups.items())]
    return {"all_native_semantics_equal": not failures, "semantic_mismatches": failures,
            "independent_blocks": 5, "blocks": blocks, "summary": summary}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--plan", required=True)
    parser.add_argument("--campaign", required=True)
    parser.add_argument("--root", default=str(Path(__file__).resolve().parents[4]))
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    result = {"schema": "vigilode.frg-cache-paired-diagnostic.v2",
              "scope": "Shared-host diagnostic; admission and semantic equality require the actual complete five-block campaign.",
              "G0_achieved_by_this_analysis": False}
    exit_code = 2
    try:
        admitted, ledger = admit(Path(args.root).resolve(), Path(args.plan), Path(args.campaign))
        result.update(compare(admitted))
        result.update(admission="ADMITTED_EXACT_FROZEN_CAMPAIGN", bound_inputs=ledger,
                      verified_timing_arms=10, verified_records_per_timing_arm=144,
                      verified_warmup_and_allocation_records_per_arm=48)
        exit_code = 0 if result["all_native_semantics_equal"] else 1
    except AdmissionError as exc:
        result.update(admission="REJECTED", failure_code=exc.code, failure_detail=exc.detail)
    except (OSError, ValueError, KeyError, TypeError) as exc:
        result.update(admission="REJECTED", failure_code="MALFORMED_OR_UNREADABLE_INPUT", failure_detail=repr(exc))
    with Path(args.out).open("x") as stream:
        json.dump(result, stream, indent=2); stream.write("\n")
    print(json.dumps({k: result[k] for k in ["admission", "failure_code", "independent_blocks", "all_native_semantics_equal"] if k in result}))
    raise SystemExit(exit_code)


if __name__ == "__main__":
    main()
