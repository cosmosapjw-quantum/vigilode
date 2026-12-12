#!/usr/bin/env python3
"""Fail-closed consumer for a preregistered campaign and independently pinned receipts."""
import hashlib
import json
import math
import re
import struct
import sys
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def load(data):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON key: {key}")
            result[key] = value
        return result

    def invalid(value):
        raise ValueError(f"invalid JSON number: {value}")

    return json.loads(data, object_pairs_hook=unique, parse_constant=invalid)


def exact_keys(rows, key, expected):
    index = {}
    for row in rows:
        label = row[key]
        require(label not in index, f"duplicate {key}: {label}")
        index[label] = row
    require(set(index) == set(expected), f"{key} cells missing or unexpected")
    return index


def number(bits):
    require(isinstance(bits, str) and re.fullmatch(r"[0-9a-f]{16}", bits), "invalid state bits")
    value = struct.unpack(">d", bytes.fromhex(bits))[0]
    require(math.isfinite(value), "nonfinite state/time")
    return value


def trajectory(row, cell):
    require(row["status"] == "success", "solver failed")
    require(row["last_t_bits"] == cell["end"], "solver did not reach target time")
    t = [number(x) for x in row["t_bits"]]
    y = row["y_bits"]
    require(len(t) == len(y) and len(t) > 0, "incomplete trajectory")
    require(row["t_bits"][0] == cell["start"] and row["t_bits"][-1] == cell["end"],
            "trajectory endpoints do not match the request")
    require(all(a < b for a, b in zip(t, t[1:])), "unordered or duplicate times")
    if "grid" in cell:
        require(row["t_bits"] == cell["grid"], "sampling grid mismatch")
    for state in y:
        require(len(state) == cell["dimension"], "wrong state dimension")
        for value in state:
            number(value)
    counters = row["counters"]
    required = set(cell["counter_fields"])
    optional = set(cell.get("zero_omitted_counter_fields", ()))
    require(required <= set(counters) <= required | optional, "counter fields mismatch")
    require(all(type(v) is int and v >= 0 for v in counters.values()), "bad counters")
    require(all(counters[k] > 0 for k in optional & set(counters)), "zero counter should be omitted")


def provenance(root, expected):
    def bound_bytes(name, digest):
        path = (root / name).resolve()
        require(path.is_relative_to(root), "artifact outside evidence root")
        data = path.read_bytes()
        require(sha(data) == digest, f"incorrect digest: {name}")
        return data

    receipt = load(bound_bytes(expected["receipt"], expected["receipt_sha256"]))
    for field in ("campaign", "label", "argv", "source_commit", "source_tree", "source_manifest_sha256",
                  "source_path", "test_binary", "binary_sha256", "log", "log_sha256", "build_receipt",
                  "build_receipt_sha256"):
        require(receipt[field] == expected[field], f"run identity mismatch: {field}")
    require(receipt["exit_code"] == 0, "consumer failed")
    build = load(bound_bytes(receipt["build_receipt"], receipt["build_receipt_sha256"]))
    for field in ("campaign", "source_commit", "source_tree", "source_manifest_sha256", "source_path",
                  "test_binary", "binary_sha256"):
        require(build[field] == receipt[field], f"build identity mismatch: {field}")
    require(build["fresh"] is False and build["exit_code"] == 0, "build did not compile this source")
    require(build["argv"] == expected["build_argv"], "build argv mismatch")
    bound_bytes(receipt["test_binary"], receipt["binary_sha256"])
    bound_bytes(expected["source_manifest"], receipt["source_manifest_sha256"])
    return load(bound_bytes(receipt["log"], receipt["log_sha256"]))


def validate(plan, root):
    root = root.resolve(strict=True)
    require(plan["mode"] in ("state_identity", "comparison"), "unknown evidence mode")
    expected_arms = plan["arms"]
    require(set(expected_arms) == {"before", "after"}, "exactly two named arms required")
    require(expected_arms["before"]["source_commit"] != expected_arms["after"]["source_commit"],
            "arms use the same commit")
    require(expected_arms["before"]["binary_sha256"] != expected_arms["after"]["binary_sha256"],
            "arms use the same binary")
    observed = {}
    for name, expected in expected_arms.items():
        require(expected["campaign"] == plan["campaign"] and expected["label"] == name,
                "stale campaign or inconsistent label")
        log = provenance(root, expected)
        require(log["campaign"] == plan["campaign"] and log["label"] == name, "stale run log")
        rows = exact_keys(log["rows"], "cell", plan["cells"])
        for key, cell in plan["cells"].items():
            row = rows[key]
            trajectory(row, cell)
            for field, value in cell.get("metadata", {}).items():
                require(row[field] == value, f"unexpected {field}")
            route = cell["routes"][name]
            for field in ("driver_id", "entry_point"):
                require(row[field] == route[field], f"unexpected {field}")
        observed[name] = rows
    for key, cell in plan["cells"].items():
        before, after = (observed[name][key] for name in ("before", "after"))
        if plan["mode"] == "state_identity":
            for field in ("t_bits", "y_bits", "status", "counters"):
                require(before[field] == after[field], f"{key}: {field} mismatch")
        else:
            require(before["driver_id"] != after["driver_id"], "identical actual drivers")
            require(before["t_bits"] == after["t_bits"] == cell["grid"], "incomparable grids")
            reference = cell["reference_bits"]
            trajectory(dict(before, y_bits=reference), cell)
            for row in (before, after):
                require(math.isfinite(row["seconds"]) and row["seconds"] > 0, "invalid timing")
                actual = max(abs(number(v) - number(r)) for state, ref in zip(row["y_bits"], reference)
                             for v, r in zip(state, ref))
                require(cell["error_band"][0] <= actual <= cell["error_band"][1],
                        "achieved error outside the preregistered overlap")
                require(row["error"] == actual, "incorrect reported error")
            disagreement = max(abs(number(a) - number(b))
                               for x, y in zip(before["y_bits"], after["y_bits"])
                               for a, b in zip(x, y))
            require(disagreement <= cell["agreement"], "reference agreement failed")


if __name__ == "__main__":
    try:
        plan_path, evidence_root = sys.argv[1:]
        validate(load(Path(plan_path).read_bytes()), Path(evidence_root))
    except (ValueError, KeyError, OSError, TypeError, AttributeError) as error:
        sys.exit(f"REJECT: {error}")
    print("PASS")
