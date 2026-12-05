"""Synthetic complete fixture plus three isolated admission counterexamples."""
from pathlib import Path
import copy
import hashlib
import importlib.util
import json
import subprocess
import sys

HERE = Path(__file__).resolve().parent
OUT = HERE / "computations/admission-001"
FIXTURE = OUT / "synthetic_fixture"


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x") as stream:
        json.dump(value, stream, separators=(",", ":"))
        stream.write("\n")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    spec = importlib.util.spec_from_file_location("analyzer", HERE / "analyze_cache_pairs_v2.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    plan = {"schema": "vigilode.frg.completed-cache.paired-plan.v1",
            "frozen_before_first_native_timing": True, "axes": module.AXES,
            "blocks": module.ORDERS, "technical_iterations_per_cell": 3,
            "independent_blocks": 5, "warmups_per_binary": 1,
            "allocation_separate_binary": True, "allocation_iterations": 1,
            "global_run_budget_seconds": 300, "per_process_budget_seconds": 20,
            "claim_authority": "diagnostic_only",
            "adaptive": {"h": "1/32", "rtol": 1, "atol": 1, "initial_step": "1/32",
                         "min_step": "1/32", "max_step": "1/32", "max_attempts": 4},
            "synthetic_fixture_only": True}
    plan_path = FIXTURE / "PLAN.json"; write(plan_path, plan)
    identities = {}
    for name in ["baseline", "candidate", "baseline_alloc", "candidate_alloc"]:
        binary = FIXTURE / "binaries" / name
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(("SYNTHETIC NONEXECUTABLE IDENTITY " + name).encode())
        manifest = FIXTURE / "meta" / (name + ".source.json")
        write(manifest, {"synthetic_fixture_only": True, "arm": name})
        receipt = FIXTURE / "meta" / (name + ".receipt.json")
        write(receipt, {"synthetic_fixture_only": True, "exit_code": 0, "timed_out": False,
                        "source_changed_during_run": [],
                        "source_manifest": str(manifest.relative_to(FIXTURE)),
                        "source_manifest_sha256": sha(manifest)})
        identities[name] = {"path": str(binary), "sha256": sha(binary), "bytes": binary.stat().st_size,
                            "build_receipt": str(receipt.relative_to(FIXTURE)),
                            "build_receipt_sha256": sha(receipt), "source_manifest_sha256": sha(manifest)}
    sequence = [("warmup_" + arm, arm, 1, False) for arm in ["baseline", "candidate"]]
    for block, order in enumerate(module.ORDERS, 1):
        for letter in order:
            arm = "baseline" if letter == "A" else "candidate"
            sequence.append((f"block{block:02d}_" + arm, arm, 3, False))
    sequence += [("allocation_" + arm, arm, 1, True) for arm in ["baseline", "candidate"]]
    runs = []
    for label, arm, iterations, alloc in sequence:
        rows = []
        for route, n, m, lift, iteration, reuse in sorted(module.expected_keys(iterations)):
            elapsed = 1000 if arm == "baseline" else 900
            setup = 0 if reuse else 500
            rows.append({"route": route, "dimension": n, "interior_queries": m,
                         "lifted": lift, "iteration": iteration, "workspace_reused": reuse,
                         "complete": True, "final_time_bits": module.bits(module.H),
                         "final_state_bits": [module.bits(1.0)] * n,
                         "requested_times_bits": [module.bits(module.H * i / (m + 1)) for i in range(m + 2)],
                         "sample_bits": [[module.bits(1.0)] * n for _ in range(m + 2)],
                         "work_counters_debug": "SYNTHETIC WorkCounters { rhs_calls: 1 }",
                         "stats": {"attempts": 1, "accepted_steps": 1, "emitted_samples": m + 2},
                         "max_absolute_error_named_riccati_reference": 0.25,
                         "integration_output_ns": elapsed, "solver_setup_ns": setup,
                         "solver_setup_plus_integration_output_ns": elapsed + setup})
        raw = {"schema": "vigilode.frg-dense-cache-probe.v1", "label": label,
               "allocator_instrumented": alloc, "iterations": iterations,
               "all_complete": True, "model": module.MODEL,
               "synthetic_fixture_only": True, "records": rows}
        path = FIXTURE / "raw" / (label + ".json"); write(path, raw)
        binary = identities[arm + ("_alloc" if alloc else "")]["path"]
        runs.append({"label": label, "arm": arm, "allocator_instrumented": alloc,
                     "argv": [binary, "--label", label, "--iterations", str(iterations), "--out", str(path)],
                     "exit_code": 0, "timed_out": False, "process_wall_seconds": 0.01,
                     "output": str(path.relative_to(FIXTURE)), "output_sha256": sha(path),
                     "output_bytes": path.stat().st_size, "records": len(rows), "all_complete": True})
    campaign = {"schema": "vigilode.cache-five-block-campaign.v1", "plan_sha256": sha(plan_path),
                "binary_identity": identities, "runs": runs, "status": "COMPLETE",
                "scope": "diagnostic_only", "whole_campaign_budget_seconds": 300,
                "total_wall_seconds": 0.14, "synthetic_fixture_only": True}
    cases = [("positive_synthetic_only", campaign, 0, None)]
    for name, mutation, expected in [
        ("empty_records", lambda rows: [], "EMPTY_RECORDS"),
        ("missing_row", lambda rows: rows[:-1], "MISSING_GRID_ROWS")]:
        changed = copy.deepcopy(campaign)
        run = changed["runs"][2]
        data = json.loads((FIXTURE / run["output"]).read_text())
        data["records"] = mutation(data["records"])
        raw_path = FIXTURE / "negative_raw" / (name + ".json"); write(raw_path, data)
        run.update(output=str(raw_path.relative_to(FIXTURE)), output_sha256=sha(raw_path),
                   output_bytes=raw_path.stat().st_size, records=len(data["records"]))
        run["argv"][-1] = str(raw_path)
        cases.append((name, changed, 2, expected))
    changed = copy.deepcopy(campaign)
    for field in ["output", "output_sha256", "output_bytes", "records"]:
        changed["runs"][3][field] = changed["runs"][2][field]
    changed["runs"][3]["argv"][-1] = changed["runs"][2]["argv"][-1]
    cases.append(("duplicate_arm", changed, 2, "DUPLICATE_ARM_PATH"))
    outcomes = []
    for name, data, expected_exit, expected_code in cases:
        campaign_path = FIXTURE / (name + ".campaign.json"); write(campaign_path, data)
        result_path = OUT / (name + ".result.json")
        argv = [sys.executable, str(HERE / "analyze_cache_pairs_v2.py"), "--root", str(FIXTURE),
                "--plan", str(plan_path), "--campaign", str(campaign_path), "--out", str(result_path)]
        proc = subprocess.run(argv, capture_output=True, text=True, timeout=15)
        (OUT / (name + ".stdout.txt")).write_text(proc.stdout)
        (OUT / (name + ".stderr.txt")).write_text(proc.stderr)
        result = json.loads(result_path.read_text())
        passed = proc.returncode == expected_exit and result.get("failure_code") == expected_code
        if expected_code is None:
            passed = passed and result.get("all_native_semantics_equal") is True and result.get("independent_blocks") == 5
        else:
            passed = passed and result.get("admission") == "REJECTED" and "all_native_semantics_equal" not in result
        outcomes.append({"case": name, "expected_exit": expected_exit, "actual_exit": proc.returncode,
                         "expected_failure_code": expected_code, "actual_failure_code": result.get("failure_code"),
                         "passed_intended_discriminator": passed, "argv": argv,
                         "campaign_sha256": sha(campaign_path), "result_sha256": sha(result_path)})
    all_passed = all(row["passed_intended_discriminator"] for row in outcomes)
    evidence = {"schema": "vigilode.frg-cache-admission-regression.v1", "synthetic_fixture_only": True,
                "actual_solver_benchmarks_executed": 0, "all_intended_discriminators_passed": all_passed,
                "cases": outcomes, "claim": "The complete synthetic control is admitted; three isolated invalid inputs are rejected by their specific intended guard, with hashes updated so unrelated hash errors cannot explain the rejection."}
    write(OUT / "evidence.json", evidence)
    print(json.dumps({"synthetic_fixture_only": True, "all_intended_discriminators_passed": all_passed,
                      "cases": [{k: r[k] for k in ["case", "actual_exit", "actual_failure_code"]} for r in outcomes]}))
    raise SystemExit(0 if all_passed else 1)


if __name__ == "__main__":
    main()
