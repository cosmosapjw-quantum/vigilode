#!/usr/bin/env python3
"""Replay the preserved H08 cost campaign into two DIAGNOSTIC observations.

No native process is launched. This calls the same bound_record/append_record
APIs as evolution.py evaluate/record. It requires the original measured source,
reference, raw output and binary bytes to remain available under the repository.

Bounded public command (use a fresh output directory):
  python3 tools/vigilode_evolution/import_cost.py \
    --out research/vigilode_evolution/20261204/harness/cost_import
"""
from __future__ import annotations
import argparse
import copy
import gzip
import hashlib
import importlib.util
import json
import math
import pathlib
import random
import resource
import signal
import statistics
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parents[2]
COST = pathlib.Path("research/vigilode_evolution/20261204/cost")
REFERENCE = pathlib.Path("research/vigilode_rdi/V2/REFERENCES.json")
MAX_RAW_BYTES = 64 * 1024**2
MAX_MEMBER_BYTES = 4 * 1024**2
MAX_JSON_BYTES = 32 * 1024**2
MAX_FILES = 5000
ARMS = ("direct", "checked-periodic")
LIVES = ("fresh", "reuse")


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def path_under(root, name):
    path = (root / name).resolve()
    require(path.is_relative_to(root), "path outside repository: " + str(name))
    return path


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024**2), b""):
            h.update(chunk)
    return h.hexdigest()


def no_constant(value):
    raise ValueError("nonfinite JSON constant: " + value)


def unique_object(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, "duplicate JSON key: " + key)
        out[key] = value
    return out


def decode(data):
    return json.loads(data, parse_constant=no_constant, object_pairs_hook=unique_object)


def read(path):
    require(path.stat().st_size <= MAX_JSON_BYTES, "JSON file exceeds bound")
    return decode(path.read_bytes())


def write_new(path, data):
    with path.open("x", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, allow_nan=False, indent=2)
        f.write("\n")


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def verify_manifest(root, directory):
    """Verify recorded input-before/input-after/current and all output bytes."""
    manifest_path = directory / "manifest.json"
    manifest = read(manifest_path)
    require(manifest["schema_version"] == 2, "Mathbox manifest version")
    run = manifest["run"]
    require(run["status"] == "completed" and run["exit_status"] == 0,
            "campaign manifest not completed")
    require(not run["missing_results"] and not run["invalid_results"],
            "manifest has missing/invalid outputs")
    require(all(x["passed"] is True for x in manifest["checks"]),
            "manifest check failed")
    require(len(manifest["input_artifacts"]) + len(manifest["outputs"]) <= MAX_FILES,
            "manifest file bound")
    refs = {}
    inputs = {}
    for item in manifest["input_artifacts"]:
        name, before, after = item["path"], item["sha256"], item["sha256_after"]
        require(name not in inputs, "duplicate manifest input")
        require(before == after, "recorded source changed during campaign: " + name)
        path = path_under(root, name)
        require(path.is_file() and digest(path) == before,
                "current input hash mismatch: " + name)
        inputs[name] = before
        refs[name] = {"path": name, "sha256": before}
    require(set(manifest["execution_artifacts"]) == set(inputs),
            "manifest execution/input set mismatch")
    outputs = {}
    for item in manifest["outputs"]:
        name = item["path"]
        require(name not in outputs, "duplicate manifest output")
        path = path_under(root, name)
        require(path.is_file() and digest(path) == item["sha256"],
                "preserved output hash mismatch: " + name)
        outputs[name] = item["sha256"]
        refs[name] = {"path": name, "sha256": item["sha256"]}
    require(set(manifest["declared_results"]) <= set(outputs),
            "declared result missing from manifest")
    name = str(manifest_path.relative_to(root))
    refs[name] = {"path": name, "sha256": digest(manifest_path)}
    return manifest, refs, inputs


def expected_rows():
    rows = []
    for life in LIVES:
        for block in range(18):
            order = ARMS if block % 2 == 0 else ARMS[::-1]
            for arm in order:
                rows.append(("warmup" if block < 3 else "timed", block - 3,
                             {"case": "H08", "arm": arm, "mode": "plain",
                              "lifecycle": life}))
    for life in LIVES:
        for mode in ("callbacks", "allocation"):
            for arm in ARMS:
                rows.append(("audit", None, {"case": "H08", "arm": arm,
                                             "mode": mode, "lifecycle": life}))
    return rows


def validate_coverage(rows):
    expected = expected_rows()
    require(len(rows) == len(expected) == 80, "campaign denominator must be 80")
    for index, (row, (stage, block, cfg)) in enumerate(zip(rows, expected), 1):
        require(row["id"] == index and row["stage"] == stage
                and row["block"] == block and row["cfg"] == cfg,
                "campaign ordering/coverage mismatch at " + str(index))
    return True


def validate_native(doc, row, ref, cost):
    """Recompute old validator fields and bind stricter semantic metadata."""
    cfg = row["cfg"]
    value = cost.safe_validate(doc, cfg, ref)
    require(value["valid"], "native validation: " + repr(value["failures"]))
    require(cost.metrics.canonical_bits(value)
            == cost.metrics.canonical_bits(row["validation"]),
            "recomputed native validation differs from preserved row")
    require(type(doc["numerical_threads"]) is int and doc["numerical_threads"] == 1,
            "native numerical thread declaration")
    require(doc["setup_charged"] is (cfg["lifecycle"] == "fresh"),
            "native setup-charge declaration")
    require(doc["same_backend_and_workspace"] is (cfg["lifecycle"] == "reuse"),
            "native lifecycle/reuse declaration")
    expected_operator = {"cells": [36, 28], "rates": [32.4, 19.6],
                         "layout": "axis0 fastest", "periodic": True,
                         "native_admission": cfg["arm"] == "checked-periodic"}
    require(doc["declared_operator"] == expected_operator, "native operator declaration")
    require(cost.metrics.canonical_bits(doc["requested_times"])
            == cost.metrics.canonical_bits(ref["times"]), "requested clock declaration")
    charged = doc["phases"]["charged_setup_seconds"]
    expected = doc["phases"]["caller_setup"]["seconds"] if doc["setup_charged"] else 0.0
    require(charged == expected, "native charged setup seconds")
    for payload in [doc["measured"]] + ([doc["prime"]] if doc["prime"] is not None else []):
        for number in payload["actual_output_times"] + [x for r in payload["states"] for x in r]:
            require(type(number) in (int, float) and math.isfinite(number),
                    "state/clock must be a finite real number, not bool")
        work = payload["native"]["work"]
        require(all(type(x) is int and x >= 0 for x in work.values()),
                "native work counters must be nonnegative integers")
        api = payload["native"]["api_receipt"]
        require(api["permissions"] == {"allow_matrix_free": False,
                                       "derivatives": "forbidden",
                                       "max_dense_dimension": 2048},
                "native derivative/matrix permission")
        require(api["observer"] == "ark43_continuous"
                and api["output_can_clip_steps"] is False
                and api["cache"] == "not_applicable"
                and api["backend_authority"] == "declared_split_operator",
                "native observer/cache/operator semantics")
        if cfg["mode"] == "plain":
            require(payload["callback_audit"] is None, "callback timing in plain run")
            require(all(x["rust_allocation"] is None for x in payload["phases"].values()),
                    "allocator instrumentation in plain run")
    require(doc["measurement_scope"] ==
            "solver=charged caller setup+integration API+post output; model, validation, JSON and process separate",
            "native time scope")
    require(value["solver_seconds"] > 0, "nonpositive measured solver time")
    return value


def raw_bytes(path):
    with gzip.open(path, "rb") as f:
        data = f.read(MAX_MEMBER_BYTES + 1)
    require(len(data) <= MAX_MEMBER_BYTES, "gzip member exceeds decompressed bound")
    return data


def comparison_contract(doc, metadata, hashes, ref, evolution):
    """Called independently for every timed native output, not copied by arm."""
    api = doc["measured"]["native"]["api_receipt"]
    life = doc["lifecycle"]
    return {
        "case": doc["case"],
        "target": 1e-6,
        "reference": {"path": str(REFERENCE), "sha256": hashes[str(REFERENCE)],
                      "kind": ref["reference_kind"], "proxy_kind": ref["reference_proxy_kind"]},
        "host": {"platform": metadata["host"],
                 "cpuinfo_sha256": evolution.identity(metadata["cpuinfo"]),
                 "affinity": metadata["affinity"], "core": metadata["core"],
                 "shared_host": metadata["shared_host"], "smt_reserved": metadata["smt_reserved"]},
        "profile": {"cargo_profile": "measurement", "rustc": metadata["rustc"],
                    "cargo": metadata["cargo"], "python": metadata["python"]},
        "threads": doc["numerical_threads"],
        "output": {"native": api["output"], "observer": api["observer"],
                   "times": doc["requested_times"], "retained_segments": 0,
                   "native_entry_point": api["native_entry_point"],
                   "output_can_clip_steps": api["output_can_clip_steps"]},
        "baseline_id": "SparseDirectImexLinear::new/FlopThreshold@" +
                       metadata["binary_sha256"]["rdi_evo_cost"],
        "metric": "wall",
        "equations": {
            "model_source": "crates/vigilode/examples/rdi_profile/models.rs",
            "model_sha256": hashes["crates/vigilode/examples/rdi_profile/models.rs"],
            "fixture": "research/vigilode_rdi/V2/fixtures/H08.json",
            "fixture_sha256": hashes["research/vigilode_rdi/V2/fixtures/H08.json"],
            "linear_operator": {k: doc["declared_operator"][k]
                                for k in ("cells", "rates", "layout", "periodic")},
            "mass": "identity", "driver": api["driver"],
            "integrator_source_sha256": hashes["crates/rodas5p-integrators/src/imex_rosenbrock.rs"],
            "rtol": doc["rtol"], "atol": doc["atol"], "T": doc["T"], "n": doc["n"]},
        "derivative_permission": api["permissions"],
        "interior_control": {"mode": api["interior_error"],
                             "global_error_certified": api["global_error_certified"]},
        "cache_policy": {"lifecycle": life, "native_receipt": api["cache"],
                         "same_backend_and_workspace": doc["same_backend_and_workspace"]},
        "setup_policy": {"caller_setup_charged": doc["setup_charged"],
                         "model_setup_charged": False, "prime_charged": False,
                         "measured_phases": ["integration_api", "post_output"],
                         "native_scope": doc["measurement_scope"]},
        "split": "diagnostic",
        "norm": "max over exact requested q12 of ||state-reference||2/max(||reference||2,1e-30)"
    }


def controls(doc, row, ref, cost, rows):
    """Five finite corruptions of the actual importer input; no native calls."""
    outcomes = []
    tests = [
        ("changed_state", lambda d: d["measured"]["states"][3].__setitem__(
            7, math.nextafter(d["measured"]["states"][3][7], math.inf))),
        ("wrong_setup_charge", lambda d: d.__setitem__("setup_charged", not d["setup_charged"])),
        ("negative_work_counter", lambda d: d["measured"]["native"]["work"].__setitem__(
            "rhs_calls", -1)),
        ("wrong_derivative_permission", lambda d: d["measured"]["native"]["api_receipt"][
            "permissions"].__setitem__("derivatives", "provided"))
    ]
    for name, mutation in tests:
        altered = copy.deepcopy(doc)
        mutation(altered)
        try:
            validate_native(altered, row, ref, cost)
        except (ValueError, KeyError, TypeError) as exc:
            outcomes.append({"control": name, "refused": True, "reason": str(exc),
                             "source_raw_stem": row["raw_stem"]})
        else:
            raise ValueError("importer control was admitted: " + name)
    try:
        validate_coverage(rows[:-1])
    except ValueError as exc:
        outcomes.append({"control": "missing_campaign_row", "refused": True, "reason": str(exc)})
    else:
        raise ValueError("missing-row control was admitted")
    return outcomes


def run(root, campaign, out):
    began = time.monotonic()
    evolution = load_module("cost_import_evolution", root / "tools/vigilode_evolution/evolution.py")
    manifest, refs, inputs = verify_manifest(root, campaign)
    preflight = root / COST / "preflight_003"
    _, pre_refs, _ = verify_manifest(root, preflight)
    refs.update(pre_refs)
    require(manifest["claim_id"] == "VIGILODE-EVO-COST-campaign", "campaign claim identity")
    metadata = read(campaign / "INPUTS.json")
    results = read(campaign / "RESULTS.json")
    pre_result, pre_input = read(preflight / "RESULTS.json"), read(preflight / "INPUTS.json")
    require(all(results[k] is True for k in ("all_pairs_admitted", "all_calls_valid",
                "all_audits_parity", "inputs_unchanged")), "preserved campaign gates")
    require(pre_result["all_pairs_admitted"] is True
            and pre_input["binary_sha256"] == metadata["binary_sha256"]
            and pre_input["source_sha256"] == metadata["source_sha256"],
            "accuracy preflight/current campaign identity")
    require(results["source_after_sha256"] == metadata["source_sha256"],
            "campaign source-before/source-after mismatch")
    for name, expected in metadata["source_sha256"].items():
        require(inputs.get(name) == expected, "manifest/consumer source mismatch: " + name)
    for name, expected in metadata["binary_sha256"].items():
        require(inputs["target/measurement/examples/" + name] == expected,
                "manifest/consumer binary mismatch")
    require(metadata["phase"] == "campaign" and metadata["core"] == 2
            and metadata["shared_host"] is True and metadata["smt_reserved"] is False,
            "measured environment contract")
    contract = read(root / COST / "CONTRACT.json")
    require(contract["profile"]["warmups"] == 3
            and contract["profile"]["timed_paired_blocks"] == 15
            and contract["profile"]["actual_error_target"] == 1e-6
            and contract["profile"]["seed"] == 20261204,
            "preregistered cost contract")
    ref = read(root / REFERENCE)["cases"]["H08"]
    cost = load_module("cost_import_preserved_validator", root / COST / "cost_campaign.py")
    rows = [decode(line) for line in (campaign / "RUNS.jsonl").read_bytes().splitlines() if line]
    validate_coverage(rows)
    require(results["native_calls"] == results["valid_calls"] == len(rows), "campaign denominator")
    docs, replay, bytes_total = {}, [], 0
    for row in rows:
        cfg = row["cfg"]
        stem = f"{row['id']:03d}_{row['stage']}_{cfg['lifecycle']}_{cfg['arm']}_{cfg['mode']}"
        require(row["raw_stem"] == stem, "raw stem identity")
        require(row["process_status"] == "completed" and row["exit_code"] == 0,
                "native process failure cannot be imported as success")
        binary = "rdi_evo_cost_alloc" if cfg["mode"] == "allocation" else "rdi_evo_cost"
        require(pathlib.Path(row["argv"][0]).name == binary and row["argv"][1:] ==
                ["run", "H08", cfg["arm"], cfg["mode"], cfg["lifecycle"], "36,28", "32.4,19.6"],
                "native argv semantics")
        raw = {}
        for channel in ("stdout", "stderr"):
            path = campaign / "raw" / (stem + "." + channel + ".gz")
            require(str(path.relative_to(root)) in refs, "raw file absent from verified manifest")
            raw[channel] = raw_bytes(path)
            bytes_total += len(raw[channel])
            require(bytes_total <= MAX_RAW_BYTES, "decompressed total bound")
            require(hashlib.sha256(raw[channel]).hexdigest() == row["raw_" + channel + "_sha256"],
                    "uncompressed raw hash mismatch")
        doc = decode(raw["stdout"])
        value = validate_native(doc, row, ref, cost)
        docs[row["id"]] = doc
        replay.append({"id": row["id"], "stage": row["stage"], "block": row["block"], "cfg": cfg,
                       "raw_stdout": str((campaign / "raw" / (stem + ".stdout.gz")).relative_to(root)),
                       "raw_stdout_sha256": row["raw_stdout_sha256"],
                       "raw_stderr_sha256": row["raw_stderr_sha256"], "validation": value,
                       "work_sha256": evolution.identity(value["work"]),
                       "prime_work_sha256": evolution.identity(value["prime"]["work"]) if value["prime"] else None})
    require(bytes_total == results["raw_bytes"], "raw byte denominator mismatch")
    normal = next(row for row in rows if row["stage"] == "timed")
    control_results = controls(docs[normal["id"]], normal, ref, cost, rows)
    source_paths = ["tools/vigilode_evolution/import_cost.py", "tools/vigilode_evolution/evolution.py"]
    source_paths += [str(p.relative_to(root)) for p in
                     sorted((root / "tools/mathharness_vigilode/mathharness_vigilode").glob("*.py"))]
    for name in source_paths:
        refs[name] = {"path": name, "sha256": digest(root / name)}
    build = read(root / COST / "BUILD_INPUTS_FINAL.json")
    require(len(build) == 1248 and all(inputs.get(k) == v for k, v in build.items()),
            "all-Rust/Cargo final build snapshot")
    name = str(COST / "BUILD_INPUTS_FINAL.json")
    refs[name] = {"path": name, "sha256": digest(root / name)}
    write_new(out / "RAW_REPLAY.json", {"native_trials": 0, "existing_raw_payloads_recomputed": 80,
              "raw_bytes": bytes_total, "timed_outputs": 60, "paired_blocks": 30, "rows": replay})
    write_new(out / "CONTROLS.json", {"synthetic_corruptions_of_existing_evidence": True,
                                    "native_trials": 0, "controls": control_results})
    for name in ("RAW_REPLAY.json", "CONTROLS.json"):
        path = out / name
        refs[str(path.relative_to(root))] = {"path": str(path.relative_to(root)), "sha256": digest(path)}
    envelopes = []
    for life in LIVES:
        selected = [r for r in replay if r["stage"] == "timed" and r["cfg"]["lifecycle"] == life]
        original = next(x for x in results["pairs"] if x["lifecycle"] == life)
        gate = cost.metrics.strict_gate([r["validation"]["E"] for r in selected],
                                       ref["reference_proxy"], 1e-6)
        require(gate == original["gate"] and gate["eligible"] is True, "recomputed same-error gate")
        arms, contracts = {}, {}
        for arm in ARMS:
            group = [r for r in selected if r["cfg"]["arm"] == arm]
            require(len(group) == 15, "arm timed denominator")
            exemplar = group[0]["validation"]
            require(all(r["validation"]["E"] == exemplar["E"]
                        and r["validation"]["vector_sha256"] == exemplar["vector_sha256"]
                        and r["work_sha256"] == group[0]["work_sha256"] for r in group),
                    "schema needs stable per-arm observed error/work; variation is not summarized silently")
            c = comparison_contract(docs[group[0]["id"]], metadata, inputs, ref, evolution)
            require(all(comparison_contract(docs[r["id"]], metadata, inputs, ref, evolution) == c
                        for r in group), "native semantic contract varied within arm")
            contracts["baseline" if arm == "direct" else "candidate"] = c
            arms[arm] = exemplar
            audits = [r for r in replay if r["stage"] == "audit" and r["cfg"]["arm"] == arm
                      and r["cfg"]["lifecycle"] == life]
            require(len(audits) == 2 and all(r["validation"]["vector_sha256"] == exemplar["vector_sha256"]
                        and r["validation"]["work"] == exemplar["work"] for r in audits),
                    "recomputed audit/plain numerical parity")
        require(contracts["candidate"] == contracts["baseline"], "native arm semantic mismatch")
        c = contracts["candidate"]
        paired, pair_refs = [], []
        for block in range(15):
            group = {r["cfg"]["arm"]: r for r in selected if r["block"] == block}
            require(set(group) == set(ARMS), "paired arm missing")
            paired.append({"candidate": group["checked-periodic"]["validation"]["solver_seconds"],
                           "baseline": group["direct"]["validation"]["solver_seconds"]})
            pair_refs.append({"block": block, "candidate_raw_id": group["checked-periodic"]["id"],
                              "baseline_raw_id": group["direct"]["id"], **paired[-1]})
        logs = [math.log(x["baseline"] / x["candidate"]) for x in paired]
        ratio = math.exp(statistics.median(logs))
        ci = cost.metrics.bootstrap_logs(logs, random.Random(20261204))
        require(logs == original["paired_log_ratios"] and ratio == original["speed_ratio_direct_over_checked"]
                and ci == original["ci95"], "recomputed paired statistics differ")
        context = {k: c[k] for k in ("case", "target", "reference", "host", "profile",
                                     "threads", "output", "baseline_id", "metric")}
        context["scope"] = "vigilode-evolution:" + evolution.identity(c)
        ev = {"schema": "vigilode-cost-import-evidence-v1", "split": "diagnostic", "lifecycle": life,
              "native_trials": 0, "campaign_manifest": str((campaign / "manifest.json").relative_to(root)),
              "campaign_manifest_sha256": digest(campaign / "manifest.json"),
              "comparison_contract": c, "gate": gate, "paired_raw_outputs": pair_refs,
              "raw_replay_sha256": digest(out / "RAW_REPLAY.json"),
              "median_paired_ratio": ratio, "bootstrap_ci95": ci, "bootstrap_seed": 20261204,
              "source_repository": manifest["repository"], "per_arm_error_and_work_constant": True,
              "work_counter_limit": "spectral direct_factorizations counts changed-shift preparation, not LU arithmetic",
              "scope": "known H08 diagnostic; no train/holdout or adaptive-learning update"}
        evidence_path = out / (life + "_evidence.json")
        write_new(evidence_path, ev)
        local_refs = dict(refs)
        relative = str(evidence_path.relative_to(root))
        local_refs[relative] = {"path": relative, "sha256": digest(evidence_path)}
        recipe = {"family": "explicit-checked-periodic-diffusion-lowering-v1",
                  "parameters": {"cells": [36, 28], "rates": [32.4, 19.6],
                                 "rows": "serial", "operator_admission": "exact CSC"}}
        record = {"context": context, "split": "diagnostic", "recipe_id": evolution.identity(recipe),
                  "recipe": recipe,
                  "implementation": "SeparableImexLinear::from_checked_sparse_periodic_diffusion@" +
                                    inputs["crates/vigilode/src/imex_spatial.rs"],
                  "baseline_implementation": c["baseline_id"],
                  "source_commit": manifest["repository"]["commit"],
                  "source_dirty": manifest["repository"]["dirty"],
                  "source_snapshot_sha256": evolution.identity(build),
                  "binary_sha256": metadata["binary_sha256"]["rdi_evo_cost"],
                  "evidence_path": relative, "evidence_sha256": digest(evidence_path),
                  "paired_times": paired, "native_trials": 0}
        for native_arm, name in (("checked-periodic", "candidate"), ("direct", "baseline")):
            value = arms[native_arm]
            record[name] = {"status": "success", "error": value["E"], "proxy": ref["reference_proxy"],
                            "work": value["work"], "comparison_context": context,
                            "output_complete": True, "permission_ok": True, "semantics_ok": True,
                            "trajectory_sha256": value["vector_sha256"],
                            "work_sha256": evolution.identity(value["work"])}
        envelope = {"comparison_contract": c, "arm_contracts": contracts, "record": record,
                    "input_output_refs": sorted(local_refs.values(), key=lambda x: x["path"])}
        bound, evaluation = evolution.bound_record(envelope, root)
        require(evaluation["evaluation"]["status"] == "MATCHED"
                and evaluation["evaluation"]["eligible_learning"] is False
                and evaluation["evaluation"]["n_pairs"] == 15
                and evaluation["evaluation"]["median_speedup"] == ratio,
                "diagnostic evaluation mismatch")
        write_new(out / (life + "_envelope.json"), envelope)
        write_new(out / (life + "_evaluation.json"), evaluation)
        envelopes.append((bound, evaluation))
    # All raw outputs and both envelopes have passed before any ledger append.
    appended = [evolution.append_record(out / "diagnostic.jsonl", record, root)
                for record, _ in envelopes]
    require(all(x["split"] == "diagnostic" and x["eligible_learning"] is False for x in appended),
            "diagnostic record unexpectedly eligible for learning")
    for item in refs.values():
        require(digest(root / item["path"]) == item["sha256"],
                "source/evidence changed during import: " + item["path"])
    return {"status": "IMPORTED_DIAGNOSTIC", "native_trials": 0, "learning_updates": 0,
            "records": len(appended), "timed_outputs": 60, "paired_blocks": 30,
            "recomputed_raw_outputs": 80, "manifest_inputs_verified": len(inputs),
            "all_rust_cargo_source_files": len(build), "verified_reference_count": len(refs),
            "sources_and_evidence_unchanged": True, "controls": len(control_results),
            "record_api": "evolution.bound_record + mathharness_vigilode.evidence.append_record",
            "observations": [{k: x[k] for k in ("observation_id", "split", "eligible_learning",
                              "status", "n_pairs", "median_speedup")} for x in appended],
            "wall_seconds": time.monotonic() - began,
            "scope": "Existing H08 evidence replay only; no new measurements or selection/learning event",
            "note": "source_commit is the original measured dirty-base commit; source_snapshot_sha256 and refs bind exact measured files"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=pathlib.Path, default=ROOT)
    parser.add_argument("--campaign", default=str(COST / "campaign_001"))
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    root = args.root.resolve()
    out = path_under(root, args.out)
    require(not out.exists(), "refuse overwrite of import directory")
    out.mkdir(parents=True)
    receipt = {"schema": "vigilode-cost-import-execution-v1", "argv": sys.argv,
               "native_trials": 0, "limits": {"wall_seconds": 60, "cpu_seconds": 60,
               "address_space_bytes": 1024**3, "raw_bytes": MAX_RAW_BYTES},
               "started_unix": time.time()}
    try:
        resource.setrlimit(resource.RLIMIT_AS, (1024**3, 1024**3))
        resource.setrlimit(resource.RLIMIT_CPU, (60, 60))
        def expired(signum, frame):
            raise TimeoutError("60 second import wall bound")
        signal.signal(signal.SIGALRM, expired)
        signal.alarm(60)
        receipt["result"] = run(root, path_under(root, args.campaign), out)
        receipt["exit_code"] = 0
    except (ValueError, KeyError, TypeError, OSError, TimeoutError, MemoryError) as exc:
        receipt["result"] = {"status": "REFUSED", "reason": type(exc).__name__ + ": " + str(exc),
                             "native_trials": 0, "learning_updates": 0,
                             "partial_artifacts_preserved": True}
        receipt["exit_code"] = 2
    finally:
        signal.alarm(0)
    receipt["artifact_sha256"] = {str(p.relative_to(root)): digest(p) for p in sorted(out.iterdir()) if p.is_file()}
    receipt["adapter_sha256"] = digest(pathlib.Path(__file__))
    write_new(out / "EXECUTION.json", receipt)
    print(json.dumps(receipt["result"], ensure_ascii=False, allow_nan=False))
    return receipt["exit_code"]


if __name__ == "__main__":
    raise SystemExit(main())
