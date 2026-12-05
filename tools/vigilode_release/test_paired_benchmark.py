#!/usr/bin/env python3
"""Discriminating semantic tests; no native solver invocation or Cargo build."""
import copy
import importlib.util
import json
import math
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("paired_benchmark", Path(__file__).with_name("paired_benchmark.py"))
bench = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(bench)


def make_raw(candidate=None, baseline=None):
    candidate = candidate or [1.0 + j/20 for j in range(15)]
    baseline = baseline or [2.0 + j/10 for j in range(15)]
    return [{
        "block": j, "order": ["candidate", "baseline"] if j % 2 == 0 else ["baseline", "candidate"],
        "candidate_seconds": candidate[j], "baseline_seconds": baseline[j],
        "candidate_receipt_sha256": "a"*64, "baseline_receipt_sha256": "b"*64,
        "candidate_stdout_sha256": "c"*64, "baseline_stdout_sha256": "d"*64,
    } for j in range(15)]


def admitted_fixture():
    raw = make_raw()
    return {
        "schema": bench.SCHEMA, "identity": {"source": "frozen"},
        "raw_pairs": raw, "candidate_error": 7e-7, "baseline_error": 7.5e-7,
        "reference_proxy": 1e-12, "target": 1e-6,
        "match": bench.error_match(7e-7, 7.5e-7, 1e-12, 1e-6),
        "timing_authority": "diagnostic_only", "eligible_learning": False,
        **bench.paired_statistics(raw),
    }


def native_fixture(pair, role="candidate", mode="plain", seconds=.01):
    plan = bench.default_plan()
    case = plan["case"]
    states = [[1.0]*(case["n"]) for _ in case["times"]]
    for row in states[1:]:
        row[0] += 1e-7
    doc = {
        "schema": "vigilode-evo-wave06-run-v1", "status": "success",
        "case": case["name"], "split": "train", "arm": pair[role],
        "mode": mode, "lifecycle": "fresh", "rtol": pair[role+"_rtol"],
        "atol": .01*pair[role+"_rtol"], "n": case["n"], "T": case["tf"],
        "max_attempts": 10000, "allocation_binary": mode == "allocation",
        "contract_metadata": {
            "equations": pair["equations"], "derivative_permission": pair["derivative_permission"],
            "interior_control": pair["interior_control"], "cache_policy": pair["cache_policy"],
            "setup_policy": "included_fresh", "norm": case["norm"], "timing_authority": "diagnostic_only",
        },
        "phases": {"solver_seconds": seconds, "caller_setup": {"seconds": seconds/4}},
        "measured": {
            "actual_output_times": case["times"], "states": states,
            "native": {"success": True, "final_time": case["tf"], "output_clipped_steps": 0,
                       "work": {"accepted_steps": 9, "jacobian_builds": 0, "jvp_calls": 0, "ft_calls": 0}},
            "phases": {
                "integration_api": {"seconds": seconds/2,
                                    "rust_allocation": {"alloc_calls": 0, "realloc_calls": 0}},
                "post_output": {"seconds": seconds/4},
            },
            "callback_audit": {"exclusive_accounting_valid": True},
        },
    }
    refs = {"cases": {"IMEX-5": {"proxy": 1e-12,
             "reference": [[1.0]*case["n"] for _ in case["times"]]}}}
    return plan, doc, refs


class StatisticsTests(unittest.TestCase):
    def test_ratio_of_medians_cannot_replace_real_pairs(self):
        # These 15 synthetic observations share the reported separate medians
        # and paired statistic. They do not reconstruct missing historical data.
        candidate_median = .017181328000000003
        baseline_median = .01968041
        actual_paired_speedup = 1.5324765365962505
        slow_candidate = baseline_median/actual_paired_speedup
        candidates = [slow_candidate]*7 + [candidate_median]*8
        baselines = [baseline_median]*7 + [actual_paired_speedup*candidate_median] + [baseline_median*.8]*7
        raw = make_raw(candidates, baselines)
        stats = bench.paired_statistics(raw)
        self.assertAlmostEqual(stats["median_speedup"], actual_paired_speedup, places=14)
        ratio_of_medians = stats["baseline_median_seconds"]/stats["candidate_median_seconds"]
        self.assertAlmostEqual(ratio_of_medians, 1.1454533665849342, places=14)
        self.assertAlmostEqual(abs(ratio_of_medians/stats["median_speedup"]-1),
                               .25254753385714135, places=14)
        self.assertNotEqual(stats["median_speedup"], ratio_of_medians)
        self.assertEqual(stats, bench.paired_statistics(raw))

    def test_missing_block_and_wrong_order_refused(self):
        raw = make_raw()
        with self.assertRaisesRegex(ValueError, "15 actual"):
            bench.paired_statistics(raw[:-1])
        raw[1]["order"] = ["candidate", "baseline"]
        with self.assertRaisesRegex(ValueError, "AB/BA"):
            bench.paired_statistics(raw)

    def test_nonfinite_timing_refused(self):
        for value in (float("nan"), float("inf"), -1.0, 0.0, True):
            raw = make_raw()
            raw[0]["candidate_seconds"] = value
            with self.assertRaises(ValueError):
                bench.paired_statistics(raw)

    def test_errors_and_targets_are_distinct(self):
        self.assertFalse(bench.error_match(2e-6, 2.1e-6, 1e-12, 1e-6)["matched"])
        self.assertFalse(bench.error_match(1e-8, 8e-7, 1e-12, 1e-6)["matched"])
        self.assertTrue(bench.error_match(7e-7, 7.5e-7, 1e-12, 1e-6)["matched"])
        for value in (float("nan"), float("inf"), -1.0):
            with self.assertRaisesRegex(ValueError, "nonfinite match"):
                bench.error_match(value, 1e-7, 1e-12, 1e-6)


class AdmissionTests(unittest.TestCase):
    def test_historical_summary_only_row_is_quarantined(self):
        old = {"record": {"paired_times": [{"candidate": .017181328, "baseline": .01968041}]},
               "evaluation": {"status": "MATCHED", "n_pairs": 1, "eligible_learning": True}}
        with self.assertRaisesRegex(ValueError, "legacy_or_summary"):
            bench.admit_for_release(old, {})
        with tempfile.TemporaryDirectory() as directory:
            src, out = Path(directory)/"legacy.jsonl", Path(directory)/"gate.json"
            src.write_text(json.dumps(old)+"\n")
            before = src.read_bytes()
            bench.quarantine_legacy(src, out)
            result = bench.load_json(out)
            self.assertEqual(result["admitted"], 0)
            self.assertEqual(result["quarantined"][0]["reason"], "historical_summary_only_no_raw_blocks")
            self.assertEqual(src.read_bytes(), before)

    def test_stale_fingerprint_and_population_refused(self):
        row = admitted_fixture()
        with self.assertRaisesRegex(ValueError, "stale provenance"):
            bench.admit_for_release(row, {"source": "changed"})
        row["n_pairs"] = 1
        with self.assertRaisesRegex(ValueError, "n_pairs/raw"):
            bench.admit_for_release(row, row["identity"])

    def test_summary_tamper_and_missing_raw_receipt_refused(self):
        row = admitted_fixture()
        row["median_speedup"] += .1
        with self.assertRaisesRegex(ValueError, "statistic replay"):
            bench.admit_for_release(row, row["identity"])
        row = admitted_fixture()
        del row["raw_pairs"][0]["candidate_receipt_sha256"]
        with self.assertRaisesRegex(ValueError, "raw pair provenance"):
            bench.admit_for_release(row, row["identity"])

    def test_diagnostic_admission_never_promotes_or_learns(self):
        row = admitted_fixture()
        result = bench.admit_for_release(row, row["identity"])
        self.assertFalse(result["eligible_learning"])
        self.assertFalse(result["production_promotion"])
        row["eligible_learning"] = True
        with self.assertRaisesRegex(ValueError, "qualification inflation"):
            bench.admit_for_release(row, row["identity"])

    def test_false_same_error_claim_refused(self):
        row = admitted_fixture()
        row["candidate_error"] = 1e-8
        with self.assertRaisesRegex(ValueError, "error matching gate"):
            bench.admit_for_release(row, row["identity"])

    def test_external_path_module_and_transitive_include_change_identity(self):
        # A Rust #[path] module outside crates is a build input even though
        # it is not in the scanner's initial crate-file selection.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            files = {
                "Cargo.toml": "[workspace]\nmembers = []\n",
                "crates/demo/src/lib.rs": '#[path = "../../../research/witness.rs"]\nmod witness;\n',
                "research/witness.rs": 'const DATA: &str = include_str!("inputs/coefficients.txt");\n',
                "research/inputs/coefficients.txt": "1/3\n",
                "research/vigilode_rdi/H0/REFERENCES.json": "{}\n",
                "research/vigilode_rdi/H2/REFERENCES.json": "{}\n",
            }
            for name, content in files.items():
                target = root/name
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(content)
            inventory = b"Cargo.toml\x00crates/demo/src/lib.rs\x00"
            with patch.object(bench.subprocess, "check_output", return_value=inventory):
                before = bench.source_files(root)
                self.assertIn("research/witness.rs", before)
                self.assertIn("research/inputs/coefficients.txt", before)
                (root/"research/inputs/coefficients.txt").write_text("1/4\n")
                after = bench.source_files(root)
            self.assertNotEqual(bench.identity(before), bench.identity(after))
            self.assertEqual(before["crates/demo/src/lib.rs"], after["crates/demo/src/lib.rs"])

    def test_stale_workspace_manifest_refused(self):
        snapshot = {"schema": bench.SOURCE_SCHEMA, "files": {"Cargo.toml": "a"*64},
                    "workspace_source_sha256": bench.identity({"Cargo.toml": "a"*64})}
        with patch.object(bench, "source_files", return_value={"Cargo.toml": "b"*64}):
            with self.assertRaisesRegex(ValueError, "stale workspace"):
                bench.verify_source(".", snapshot)


class NativeContractTests(unittest.TestCase):
    def setUp(self):
        self.pair = bench.default_plan()["pairs"][0]
        self.plan, self.doc, self.refs = native_fixture(self.pair)

    def check(self):
        return bench.validate_native(self.doc, self.plan, self.pair, "candidate", "plain", self.refs)

    def test_valid_full_cost_native_observation(self):
        result = self.check()
        self.assertGreater(result["error"], 0)
        self.assertEqual(result["seconds"], .01)
        self.assertEqual(len(result["physical_sha256"]), 64)

    def test_zip_truncation_cannot_hide_missing_component(self):
        self.doc["measured"]["states"][1].pop()
        with self.assertRaisesRegex(ValueError, "dimension mismatch"):
            self.check()

    def test_nonfinite_error_input_refused(self):
        self.doc["measured"]["states"][2][0] = float("nan")
        with self.assertRaisesRegex(ValueError, "nonfinite state"):
            self.check()

    def test_requested_clock_identity_is_exact(self):
        # A single representable clock change cannot pass approximate equality.
        self.doc["measured"]["actual_output_times"] = list(self.plan["case"]["times"])
        self.doc["measured"]["actual_output_times"][1] = math.nextafter(self.plan["case"]["times"][1], math.inf)
        with self.assertRaisesRegex(ValueError, "clock bytes"):
            self.check()

    def test_forbidden_derivative_and_timing_omissions_refused(self):
        self.doc["measured"]["native"]["work"]["jvp_calls"] = 1
        with self.assertRaisesRegex(ValueError, "forbidden derivative"):
            self.check()
        self.doc["measured"]["native"]["work"]["jvp_calls"] = 0
        self.doc["phases"]["solver_seconds"] = .005
        with self.assertRaisesRegex(ValueError, "timing scope"):
            self.check()

    def test_reference_and_output_contract_are_checked(self):
        self.refs["cases"]["IMEX-5"]["proxy"] = float("inf")
        with self.assertRaisesRegex(ValueError, "reference proxy"):
            self.check()
        self.refs["cases"]["IMEX-5"]["proxy"] = 1e-12
        self.doc["contract_metadata"]["derivative_permission"] = "full_jvp_only"
        with self.assertRaisesRegex(ValueError, "permission/output"):
            self.check()


class ArchiveTests(unittest.TestCase):
    def test_run_plan_is_frozen(self):
        plan = bench.default_plan()
        bench.validate_plan(plan)
        self.assertEqual(len(list(bench.schedule(plan))), 80)
        plan["blocks"] = 1
        with self.assertRaisesRegex(ValueError, "frozen bounded"):
            bench.validate_plan(plan)

    def test_fresh_paths_and_escape_rejection(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)/"value.json"
            bench.write_new(path, {"ok": True})
            with self.assertRaises(FileExistsError):
                bench.write_new(path, {})
            with self.assertRaisesRegex(ValueError, "escapes"):
                bench.contained(directory, "../outside")
            path.write_text('{"bad": NaN}')
            with self.assertRaisesRegex(ValueError, "nonfinite JSON"):
                bench.load_json(path)

    def test_full_raw_replay_detects_timing_and_work_drift(self):
        # Offline synthetic archive exercises the actual preservation/replay path.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root/"raw").mkdir()
            plan = bench.default_plan()
            source = {"schema": bench.SOURCE_SCHEMA, "files": {"fixture.rs": "a"*64},
                      "workspace_source_sha256": bench.identity({"fixture.rs": "a"*64}),
                      "git_head_at_freeze": "b"*40}
            build = {"schema": bench.BUILD_SCHEMA, "source_snapshot": source,
                     "binaries": {"plain": {"path": "/fixture/plain", "sha256": "c"*64},
                                  "allocation": {"path": "/fixture/alloc", "sha256": "d"*64}},
                     "build_log_sha256": bench.hashlib.sha256(b"fixture build\n").hexdigest()}
            refs = native_fixture(plan["pairs"][0])[2]
            bench.write_new(root/"PLAN.json", plan)
            bench.write_new(root/"BUILD_RECEIPT.json", build)
            bench.write_new(root/"REFERENCE.json", refs)
            (root/"HARNESS.py").write_bytes(Path(bench.__file__).read_bytes())
            (root/"BUILD.log").write_bytes(b"fixture build\n")
            fingerprint = bench.run_identity(plan, build, bench.sha_file(root/"REFERENCE.json"),
                                             bench.sha_file(root/"HARNESS.py"))
            bench.write_new(root/"INVARIANTS.json", {"identity": fingerprint})
            receipts = []
            for serial, (pair, kind, block, role, mode) in enumerate(bench.schedule(plan)):
                _, doc, _ = native_fixture(pair, role, mode, .01 if role == "candidate" else .02)
                stdout_path, stderr_path = f"raw/{serial:03d}.stdout.json", f"raw/{serial:03d}.stderr.log"
                bench.write_new(root/stdout_path, doc)
                (root/stderr_path).write_text("")
                binary_role = "allocation" if mode == "allocation" else "plain"
                receipts.append({
                    "serial": serial, "pair_id": pair["id"], "kind": kind, "block": block,
                    "role": role, "mode": mode, "identity": fingerprint,
                    "exit_code": 0, "status": "completed", "threads": bench.THREADS,
                    "command": ["taskset", "-c", "0", build["binaries"][binary_role]["path"],
                                "run", "IMEX-5", pair[role], mode, "fresh", format(pair[role+"_rtol"], ".12g")],
                    "stdout_path": stdout_path, "stdout_sha256": bench.sha_file(root/stdout_path),
                    "stderr_path": stderr_path, "stderr_sha256": bench.sha_file(root/stderr_path),
                })
            raw_path = root/"RAW_RUNS.jsonl"
            raw_path.write_text("".join(bench.canonical(x).decode()+"\n" for x in receipts))
            report = bench.recompute_run(root)
            self.assertEqual(report["raw_observations"], 80)
            self.assertEqual([x["n_pairs"] for x in report["pairs"]], [15, 15])
            self.assertEqual([x["median_speedup"] for x in report["pairs"]], [2.0, 2.0])
            self.assertEqual(report, bench.recompute_run(root))
            # Rehashing an altered observation is insufficient: work semantics drift.
            changed = bench.load_json(root/receipts[0]["stdout_path"])
            changed["measured"]["native"]["work"]["accepted_steps"] = 10
            (root/receipts[0]["stdout_path"]).write_text(json.dumps(changed))
            receipts[0]["stdout_sha256"] = bench.sha_file(root/receipts[0]["stdout_path"])
            raw_path.write_text("".join(bench.canonical(x).decode()+"\n" for x in receipts))
            with self.assertRaisesRegex(ValueError, "numerical/work drift"):
                bench.recompute_run(root)


if __name__ == "__main__":
    unittest.main(verbosity=2)
