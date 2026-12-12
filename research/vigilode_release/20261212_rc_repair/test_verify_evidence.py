#!/usr/bin/env python3
"""Synthetic negative controls. No historical campaign data is opened."""
import json
import struct
import tempfile
import unittest
from pathlib import Path

from verify_evidence import load, sha, validate


def bits(value):
    return struct.pack(">d", value).hex()


class Controls(unittest.TestCase):
    def fixture(self, root, mode="state_identity", mutation=None):
        grid = [bits(x) for x in (0.0, 0.5, 1.0)]
        state = [[bits(0.0), bits(0.0)], [bits(1.0), bits(0.0)], [bits(1.0), bits(0.0)]]
        cell = {"start": grid[0], "end": grid[-1], "grid": grid, "dimension": 2,
                "routes": {a: {"driver_id": a if mode == "comparison" else "driver",
                               "entry_point": "solve"} for a in ("before", "after")},
                "counter_fields": ["rhs"], "reference_bits": [[bits(0.0)] * 2] * 3,
                "error_band": [0.5, 1.5], "agreement": 0.8}
        plan = {"mode": mode, "campaign": "new-dev-0", "cells": {"c": cell}, "arms": {}}
        for name in ("before", "after"):
            def write(filename, data):
                raw = data if isinstance(data, bytes) else json.dumps(data).encode()
                (root / filename).write_bytes(raw)
                return filename, sha(raw)

            binary, binary_hash = write(f"{name}.bin", name.encode())
            source, source_hash = write(f"{name}.sha", name.encode())
            base = {"campaign": plan["campaign"], "source_commit": name, "source_tree": f"{name}-tree",
                    "source_manifest_sha256": source_hash, "source_path": f"/{name}/test.rs",
                    "test_binary": binary, "binary_sha256": binary_hash}
            build = dict(base, exit_code=0, fresh=False, argv=["cargo", "--test", "consumer"])
            rows = [{"cell": "c", "status": "success", "last_t_bits": grid[-1], "t_bits": list(grid),
                     "y_bits": [list(y) for y in state], "counters": {"rhs": 10},
                     "seconds": 0.01, "error": 1.0, **cell["routes"][name]}]
            log = {"campaign": plan["campaign"], "label": name, "rows": rows}
            run = dict(base, label=name, argv=[binary, "--exact", "consumer"], exit_code=0)

            if name == "after" and mutation:
                mutation(plan, run, build, log)
            log_name, log_hash = write(f"{name}.json", log)
            build_name, build_hash = write(f"{name}.build.json", build)
            expected = dict(base, label=name, argv=[binary, "--exact", "consumer"],
                            log=log_name, log_sha256=log_hash, build_receipt=build_name,
                            build_receipt_sha256=build_hash, build_argv=["cargo", "--test", "consumer"],
                            source_manifest=source)
            run = expected | run
            receipt, receipt_hash = write(f"{name}.receipt.json", run)
            plan["arms"][name] = dict(expected, receipt=receipt, receipt_sha256=receipt_hash)
        return plan

    def check(self, mutation=None, mode="state_identity", error=None):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            plan = self.fixture(root, mode, mutation)
            if error:
                with self.assertRaisesRegex((ValueError, KeyError), error):
                    validate(plan, root)
            else:
                validate(plan, root)

    def test_good_arms(self):
        self.check()
        self.check(mode="comparison")

    def test_state_negatives(self):
        def row(func):
            return lambda p, r, b, l: func(l["rows"][0])

        controls = (
            ("equal maximum, different state", row(lambda x: x["y_bits"][1].__setitem__(1, bits(0.5))),
             "y_bits mismatch"),
            ("missing required counter", row(lambda x: x["counters"].clear()), "counter fields"),
            ("missing state field", row(lambda x: x.pop("y_bits")), "y_bits"),
            ("duplicate cell", lambda p, r, b, l: l["rows"].append(l["rows"][0]), "duplicate"),
            ("missing cell", lambda p, r, b, l: l["rows"].clear(), "cells missing"),
            ("partial", row(lambda x: (x["t_bits"].pop(), x["y_bits"].pop())), "endpoints"),
            ("missing state component", row(lambda x: x["y_bits"][1].pop()), "dimension"),
            ("nan", row(lambda x: x["y_bits"][1].__setitem__(0, bits(float("nan")))), "nonfinite"),
            ("inf", row(lambda x: x["y_bits"][1].__setitem__(0, bits(float("inf")))), "nonfinite"),
            ("claimed grid despite partial", row(lambda x: x.update(last_t_bits=bits(0.5))), "reach target"),
            ("failure claiming target", row(lambda x: x.update(status="failed")), "failed"),
            ("stale log", lambda p, r, b, l: l.update(campaign="previous"), "stale run log"),
        )
        for label, mutation, error in controls:
            with self.subTest(label=label):
                self.check(mutation, error=error)

    def test_provenance_negatives(self):
        for field, value in (("label", "before"), ("argv", []), ("source_path", "/wrong"),
                             ("log_sha256", "wrong"), ("log", "before.json"),
                             ("source_commit", "wrong"), ("source_tree", "wrong"),
                             ("binary_sha256", "wrong"), ("test_binary", "before.bin"),
                             ("build_receipt", "before.build.json"), ("campaign", "old-dev")):
            with self.subTest(field=field):
                self.check(lambda p, r, b, l: r.update({field: value}), error=field)
        self.check(lambda p, r, b, l: b.update(source_path="/wrong"), error="build identity")
        self.check(lambda p, r, b, l: b.update(fresh=True), error="did not compile")
        self.check(lambda p, r, b, l: b.update(argv=["cargo", "build"]), error="build argv")

    def test_payload_byte_binding(self):
        for key in ("test_binary", "log", "source_manifest", "build_receipt"):
            with self.subTest(payload=key), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                plan = self.fixture(root)
                path = root / plan["arms"]["after"][key]
                path.write_bytes(path.read_bytes() + b" ")
                with self.assertRaisesRegex(ValueError, "incorrect digest"):
                    validate(plan, root)

    def test_same_actual_driver(self):
        def mutation(plan, run, build, log):
            log["rows"][0]["driver_id"] = "before"
            plan["cells"]["c"]["routes"]["after"]["driver_id"] = "before"
        self.check(mutation, mode="comparison", error="identical actual drivers")

    def test_zero_omitted_counter_fields(self):
        def apply(plan, run, build, log):
            plan["cells"]["c"]["zero_omitted_counter_fields"] = ["matvecs"]
            log["rows"][0]["counters"]["matvecs"] = 8
        self.check(apply, mode="comparison")
        self.check(apply, error="counters mismatch")

    def test_duplicate_json_keys(self):
        with self.assertRaisesRegex(ValueError, "duplicate"):
            load('{"status":1,"status":2}')


if __name__ == "__main__":
    unittest.main(verbosity=2)
