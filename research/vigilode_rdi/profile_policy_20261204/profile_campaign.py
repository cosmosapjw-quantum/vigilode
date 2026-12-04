#!/usr/bin/env python3
"""Finite, frozen protocol for repair003. Standard library; independent validation.

The native executable's zero exit is never treated as numerical success. Raw
stdout/stderr are preserved for every launch, including warmups and failures.
Times from callbacks/allocation modes never enter plain timing ratios.
"""
from __future__ import annotations
import argparse
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import random
import resource
import signal
import statistics
import struct
import subprocess
import time

CASES = ["H01", "H04", "H08", "IMEX-1"]
TARGETS = [1e-4, 1e-6, 1e-8]
MAX_RAW_BYTES = 2 * 1024**3
MAX_CALL_BYTES = 32 * 1024**2
MEMORY_BYTES = 8 * 1024**3
THREAD_VARS = ["OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS",
               "RAYON_NUM_THREADS", "NUMEXPR_NUM_THREADS", "BLIS_NUM_THREADS"]
SERIAL_KEYS = ["case", "arm", "rtol", "q", "mode", "lifecycle"]


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + "\n")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def bits(x):
    return struct.pack("<d", float(x))


def canonical_bits(value):
    """Typed equality for independently generated frozen model data."""
    if isinstance(value, dict):
        return {k: canonical_bits(v) for k, v in value.items()}
    if isinstance(value, list):
        return [canonical_bits(v) for v in value]
    if isinstance(value, float):
        return {"binary64": bits(value).hex()}
    return value


def vector_hash(times, states):
    h = hashlib.sha256()
    h.update(struct.pack("<Q", len(times)))
    for t, row in zip(times, states):
        h.update(bits(t))
        h.update(struct.pack("<Q", len(row)))
        for x in row:
            h.update(bits(x))
    return h.hexdigest()


def reference_error(states, reference):
    errors = []
    for row, ref in zip(states, reference):
        norm = math.sqrt(math.fsum(x*x for x in ref))
        err = math.sqrt(math.fsum((x-y)*(x-y) for x, y in zip(row, ref)))
        errors.append(err / max(norm, 1e-30))
    return errors


def strict_gate(errors, proxy, target):
    lo = min(e - proxy for e in errors)
    hi = max(e + proxy for e in errors)
    ratio = hi / lo if lo > 0 else None
    return {"target": target, "reference_proxy": proxy,
            "within_target": hi <= target,
            "reference_resolved": proxy <= target / 100,
            "positive_lower_error": lo > 0,
            "upper_lower_ratio": ratio,
            "ratio_valid": ratio is not None and ratio <= 1.25,
            "eligible": hi <= target and proxy <= target / 100
                        and lo > 0 and ratio <= 1.25}


def validate_native(doc, cfg, reference):
    """No reliance on consumer's own `validation.valid` as scientific proof."""
    failures = []
    def check(ok, label):
        if not ok:
            failures.append(label)
    for key in SERIAL_KEYS:
        check(doc.get(key) == cfg[key], "identity:" + key)
    check(doc.get("status") == "success", "native_status:" + str(doc.get("status")))
    expected_times = reference["times"] if cfg["q"] == 12 else [reference["times"][0], reference["times"][-1]]
    expected_states = reference["states"] if cfg["q"] == 12 else [reference["states"][0], reference["states"][-1]]
    times, states = doc.get("actual_output_times"), doc.get("states")
    shape = (isinstance(times, list) and isinstance(states, list)
             and len(times) == cfg["q"] and len(states) == cfg["q"]
             and all(isinstance(row, list) and len(row) == reference["n"] for row in states))
    check(shape, "complete_shape")
    finite = shape and all(isinstance(x, (int, float)) and math.isfinite(x)
                           for x in times + [x for row in states for x in row])
    check(finite, "finite_state_clock")
    digest = errors = None
    if finite:
        check(all(bits(a) == bits(b) for a, b in zip(times, expected_times)), "frozen_physical_clock")
        check(all(a < b for a, b in zip(times, times[1:])), "strict_clock")
        check(all(bits(a) == bits(b) for a, b in zip(states[0], reference["initial"])), "initial_binary64")
        check(bits(doc.get("final_t", math.nan)) == bits(reference["T"]), "final_t")
        check(bits(doc.get("native_final_t", math.nan)) == bits(reference["T"]), "native_final_t")
        digest = vector_hash(times, states)
        errors = reference_error(states, expected_states)
    check(doc.get("n") == reference["n"], "dimension")
    check(doc.get("validation", {}).get("valid") is True, "native_validation")
    work = doc.get("work")
    check(isinstance(work, dict) and bool(work) and
          all(type(v) is int and v >= 0 for v in work.values()), "native_work_units")
    for key in ("attempts", "accepted", "rejected"):
        check(type(doc.get(key)) is int and doc[key] >= 0, "counter:" + key)
    if all(type(doc.get(k)) is int for k in ("attempts", "accepted", "rejected")):
        check(doc["attempts"] == doc["accepted"] + doc["rejected"], "attempt_accounting")
    phases = doc.get("phases", {})
    expected_phase = ("model_setup", "caller_setup", "integration_api", "post_output", "validation")
    phase_ok = all(isinstance(phases.get(k), dict) and isinstance(phases[k].get("seconds"), (int, float))
                   and math.isfinite(phases[k]["seconds"]) and phases[k]["seconds"] >= 0 for k in expected_phase)
    check(phase_ok, "finite_phase_seconds")
    if phase_ok:
        total = phases["integration_api"]["seconds"] + phases["post_output"]["seconds"]
        if cfg["lifecycle"] == "fresh":
            total += phases["caller_setup"]["seconds"]
        got = doc.get("solver_call_seconds", math.nan)
        check(math.isfinite(got) and got > 0 and math.isclose(got, total, rel_tol=1e-14, abs_tol=1e-18), "time_partition")
        check(phases["caller_setup"].get("charged_to_measured_call") == (cfg["lifecycle"] == "fresh"), "setup_charge")
    receipt = doc.get("api_receipt", {})
    check(bool(receipt.get("entry_point")) and bool(receipt.get("native_entry_point")), "executed_API_receipt")
    check(receipt.get("global_error_certified") is False, "no_global_certificate")
    check(str(receipt.get("interior_error")).lower() == "off", "requested_interior_off")
    expected_output = ("retained_continuous" if cfg["arm"].endswith("-full") else
                       "endpoints" if cfg["arm"] == "ark43-endpoints" else
                       "step_landings" if cfg["arm"] == "dopri-clipped" else "requested_samples")
    check(receipt.get("output") == expected_output, "output_contract")
    check(receipt.get("output_can_clip_steps") == (cfg["arm"] == "dopri-clipped"), "clipping_contract")
    if cfg["mode"] == "plain":
        check(doc.get("callback_profile") is None, "plain_no_callback_hooks")
        check(doc.get("allocation_profile") is None, "plain_no_allocator")
    if cfg["mode"] == "callbacks":
        cb = doc.get("callback_profile")
        check(isinstance(cb, dict) and cb.get("exclusive_accounting_valid") is True, "exclusive_callbacks")
        check(doc.get("allocation_profile") is None, "callback_no_allocator")
    if cfg["mode"] == "allocation":
        a = doc.get("allocation_profile")
        check(isinstance(a, dict), "allocation_audit_present")
        if isinstance(a, dict):
            check(a.get("foreign_allocation_calls") is None and a.get("foreign_allocation_bytes") is None
                  and a.get("peak_live_bytes") is None, "foreign_memory_unmeasured")
        check(doc.get("callback_profile") is None, "allocator_no_callback_hooks")
    if cfg["mode"] != "allocation" and phase_ok:
        check(all(phases[k].get("rust_allocation") is None for k in expected_phase), "plain_phase_allocation_null")
    reuse = doc.get("reuse_receipt", {})
    if cfg["lifecycle"] == "reuse":
        prime = reuse.get("prime")
        check(reuse.get("cache", {}).get("same_workspace_and_backend") is True, "same_object_reuse")
        check(reuse.get("prime_state_bits_equal") is True, "reported_prime_parity")
        check(reuse.get("prime_validation", {}).get("valid") is True, "prime_validation")
        if isinstance(prime, dict) and digest is not None:
            check(prime.get("success") is True, "prime_success")
            check(vector_hash(prime["actual_output_times"], prime["states"]) == digest, "independent_prime_parity")
        else:
            check(False, "prime_present")
    else:
        check(reuse.get("prime") is None, "fresh_no_prime")
    return {"valid": not failures, "failures": failures,
            "state_clock_sha256_binary64": digest,
            "errors_by_requested_time": errors,
            "max_error": max(errors) if errors else None,
            "endpoint_error": errors[-1] if errors else None,
            "interior_error": max(errors[1:-1]) if errors and len(errors) > 2 else None,
            "reference_proxy": reference["reference_proxy"]}


def child_limits():
    resource.setrlimit(resource.RLIMIT_AS, (MEMORY_BYTES, MEMORY_BYTES))
    resource.setrlimit(resource.RLIMIT_CPU, (120, 121))
    os.sched_setaffinity(0, {2})


def launch(argv, env, timeout=120):
    start = time.perf_counter()
    p = subprocess.Popen(argv, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         env=env, start_new_session=True, preexec_fn=child_limits)
    try:
        out, err = p.communicate(timeout=timeout)
        status = "completed" if p.returncode == 0 else "failed"
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        out, err = p.communicate()
        status = "timeout"
    if len(out) + len(err) > MAX_CALL_BYTES:
        status = "output-limit"
    return status, p.returncode, out, err, time.perf_counter() - start


def med(x):
    return statistics.median(x)


def quantile(xs, p):
    vals = sorted(xs)
    x = (len(vals)-1)*p
    i = int(x)
    return vals[i] + (vals[min(i+1, len(vals)-1)]-vals[i])*(x-i)


def bootstrap_logs(logs, rng, draws=10000):
    n = len(logs)
    draws = [math.exp(med([logs[rng.randrange(n)] for _ in range(n)])) for _ in range(draws)]
    return [quantile(draws, .025), quantile(draws, .975)]


def protocol_pairs():
    out = []
    for case in CASES:
        for q in (2, 12):
            for life in ("fresh", "reuse"):
                out.append({"id": f"{case}_q{q}_{life}", "case": case, "rtol": 1e-8,
                            "q": q, "lifecycle": life, "arms": ["ark43-full", "ark43-endpoints" if q == 2 else "ark43-sampled"]})
    out.append({"id": "H04_k1_reset_q12_fresh", "case": "H04", "rtol": 1e-6,
                "q": 12, "lifecycle": "fresh", "arms": ["k1-sampled", "reset-sampled"]})
    return out


def summarize_pairs(rows, pairs):
    rng = random.Random(20261203)
    output = []
    hierarchy = {}
    for pair in pairs:
        group = [r for r in rows if r.get("pair_id") == pair["id"] and r["kind"] == "primary"]
        tested = [r for r in group if r["block"] >= 3]
        byblock = {}
        for r in tested:
            byblock.setdefault(r["block"], {})[r["arm"]] = r
        complete = len(group) == 36 and len(tested) == 30 and len(byblock) == 15
        complete = complete and all(r["independent_validation"]["valid"] for r in group)
        identity_required = pair["arms"][0] == "ark43-full"
        parity = bool(byblock) and all(len(v) == 2 and all(r["independent_validation"]["valid"] and r["independent_validation"].get("state_clock_sha256_binary64") and isinstance(r.get("work"), dict) for r in v.values())
                     and len({r["independent_validation"]["state_clock_sha256_binary64"] for r in v.values()}) == 1
                     and len({json.dumps(r["work"], sort_keys=True) for r in v.values()}) == 1
                     and len({(r["attempts"], r["accepted"], r["rejected"]) for r in v.values()}) == 1 for v in byblock.values())
        errors = [r["independent_validation"]["max_error"] for r in tested
                  if r["independent_validation"]["max_error"] is not None]
        gates = [strict_gate(errors, tested[0]["independent_validation"]["reference_proxy"], t) for t in TARGETS] if complete else []
        admitted = complete and (parity or not identity_required) and any(g["eligible"] for g in gates)
        logs = []
        if admitted:
            for block in sorted(byblock):
                v = byblock[block]
                logs.append(math.log(v[pair["arms"][0]]["solver_call_seconds"] / v[pair["arms"][1]]["solver_call_seconds"]))
        arms = {}
        for arm in pair["arms"]:
            rr = [r for r in tested if r["arm"] == arm and r["independent_validation"]["valid"]]
            if rr:
                arms[arm] = {"solver_seconds_median": med([r["solver_call_seconds"] for r in rr]),
                             "phase_seconds_median": {k: med([r["phases"][k]["seconds"] for r in rr]) for k in rr[0]["phases"]},
                             "error_range": [min(r["independent_validation"]["max_error"] for r in rr), max(r["independent_validation"]["max_error"] for r in rr)],
                             "accepted": rr[0]["accepted"], "rejected": rr[0]["rejected"], "work": rr[0]["work"],
                             "api_receipt": rr[0]["api_receipt"], "storage": rr[0]["storage"]}
        result = {**pair, "expected_plain_calls": 36, "observed_plain_calls": len(group), "all_records_valid": complete,
                  "bitwise_state_work_parity_required": identity_required, "bitwise_state_work_parity": parity,
                  "strict_same_error_gates": gates, "timing_admitted": admitted,
                  "ratio_orientation": pair["arms"][0] + " / " + pair["arms"][1],
                  "paired_speed_ratio": math.exp(med(logs)) if logs else None,
                  "paired_speed_ratio_ci95": bootstrap_logs(logs, rng) if logs else None,
                  "paired_log_ratios": logs, "arms_summary": arms}
        output.append(result)
        if logs and identity_required:
            hierarchy.setdefault((pair["q"], pair["lifecycle"]), []).append((pair["case"], logs))
    strata = []
    for (q, life), cases in hierarchy.items():
        draws = []
        for _ in range(10000):
            selected = [cases[rng.randrange(len(cases))] for _ in cases]
            draws.append(math.exp(med([med([logs[rng.randrange(len(logs))] for _ in logs]) for _, logs in selected])))
        strata.append({"q": q, "lifecycle": life, "case_count": len(cases), "cases": [c for c, _ in cases],
                       "case_balanced_median_ratio": math.exp(med([med(logs) for _, logs in cases])),
                       "hierarchical_ci95": [quantile(draws, .025), quantile(draws, .975)],
                       "scope": "shared-host selected-case diagnostic; same output and lifecycle only"})
    return output, strata


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, required=True)
    ap.add_argument("--output", type=Path, required=True)
    args = ap.parse_args()
    root, output = args.root.resolve(), args.output.resolve()
    output.mkdir(exist_ok=True)
    raw = output / "raw"
    raw.mkdir(exist_ok=False)
    refs = json.loads((root / "research/vigilode_rdi/V2/REFERENCES.json").read_text())["cases"]
    env = os.environ.copy()
    env.update({k: "1" for k in THREAD_VARS})
    plain = root / "target/measurement/examples/rdi_profile"
    alloc = root / "target/measurement/examples/rdi_profile_alloc"
    metadata = {"binary_sha256": {str(p.relative_to(root)): sha(p.read_bytes()) for p in (plain, alloc)},
                "cpu_affinity": sorted(os.sched_getaffinity(0)), "native_cpu_affinity": [2],
                "threads": {k: env[k] for k in THREAD_VARS}, "started_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}
    dump(output / "RUN_METADATA.json", metadata)
    rows, fixture_checks = [], []
    total_bytes = 0
    def retain(run_id, out, err):
        nonlocal total_bytes
        total_bytes += len(out) + len(err)
        for suffix, data in (("stdout", out), ("stderr", err)):
            (raw / f"{run_id}.{suffix}.gz").write_bytes(gzip.compress(data, compresslevel=6, mtime=0))
        if total_bytes > MAX_RAW_BYTES:
            raise RuntimeError("aggregate raw output cap exceeded; prior raw outputs preserved")
        return {"stdout_file": f"raw/{run_id}.stdout.gz", "stdout_sha256": sha(out), "stdout_bytes": len(out),
                "stderr_file": f"raw/{run_id}.stderr.gz", "stderr_sha256": sha(err), "stderr_bytes": len(err)}
    for case in CASES:
        status, code, out, err, seconds = launch([str(plain), "fixture", case], env)
        evidence = retain("fixture_" + case, out, err)
        expected = json.loads((root / f"research/vigilode_rdi/V2/fixtures/{case}.json").read_text())
        actual = json.loads(out) if status == "completed" else {}
        for value in (expected, actual):
            value.pop("execution", None)
        valid = status == "completed" and canonical_bits(actual) == canonical_bits(expected)
        fixture_checks.append({"case": case, "valid": valid, "comparison": "all model keys; binary64 bit identity; execution provenance excluded only", **evidence})
    dump(output / "FIXTURE_CHECKS.json", fixture_checks)
    if not all(r["valid"] for r in fixture_checks):
        dump(output / "RESULTS.json", {"status": "fixture_mismatch", "fixture_checks": fixture_checks})
        raise SystemExit(2)
    def run(cfg, kind, **labels):
        number = len(rows)
        run_id = f"{number:04d}_{cfg['case']}_{cfg['arm']}_q{cfg['q']}_{cfg['lifecycle']}_{cfg['mode']}"
        binary = alloc if cfg["mode"] == "allocation" else plain
        argv = [str(binary), "run", cfg["case"], cfg["arm"], format(cfg["rtol"], ".17g"), str(cfg["q"]), cfg["mode"], cfg["lifecycle"]]
        status, code, stdout, stderr, outer = launch(argv, env)
        evidence = retain(run_id, stdout, stderr)
        try:
            doc = json.loads(stdout)
            independent = validate_native(doc, cfg, refs[cfg["case"]])
        except Exception as exc:
            doc = {}
            independent = {"valid": False, "failures": ["parse_or_validator:" + repr(exc)], "max_error": None}
        if status != "completed":
            independent["valid"] = False
            independent["failures"].append("process:" + status)
        # Drop repeated vectors from index only; exact raw stdout is retained.
        compact = {k: v for k, v in doc.items() if k not in ("states", "reuse_receipt", "requested_output_times", "actual_output_times")}
        reuse = doc.get("reuse_receipt", {})
        compact["reuse_summary"] = {k: v for k, v in reuse.items() if k != "prime"}
        prime = reuse.get("prime")
        if isinstance(prime, dict):
            compact["reuse_summary"]["prime"] = {k: v for k, v in prime.items() if k not in ("states", "actual_output_times")}
        row = {**compact, **cfg, "run_id": run_id, "kind": kind, **labels,
               "command": argv, "exit_code": code, "process_status": status,
               "outer_process_seconds": outer, "independent_validation": independent, **evidence}
        rows.append(row)
        with (output / "RUNS.jsonl").open("a") as f:
            f.write(json.dumps(row, allow_nan=False) + "\n")
        if number % 36 == 0 or not independent["valid"]:
            print(json.dumps({"completed_calls": len(rows), "run_id": run_id, "valid": independent["valid"], "failures": independent["failures"]}), flush=True)
        return row
    pairs = protocol_pairs()
    for pair in pairs:
        for block in range(18):
            arms = pair["arms"] if block % 2 == 0 else pair["arms"][::-1]
            for leg, arm in enumerate(arms):
                run({k: pair[k] for k in ("case", "rtol", "q", "lifecycle")} | {"arm": arm, "mode": "plain"},
                    "primary", pair_id=pair["id"], block=block, leg_order=leg, warmup=block < 3)
    # Independent modes are deliberately run after all primary timing.
    unique = {}
    for pair in pairs:
        for arm in pair["arms"]:
            cfg = {k: pair[k] for k in ("case", "rtol", "q", "lifecycle")} | {"arm": arm}
            unique[tuple(cfg.values())] = cfg
    for cfg in unique.values():
        for mode in ("callbacks", "allocation"):
            run(cfg | {"mode": mode}, "instrumentation_audit")
    diagnostic = []
    for q in (2, 12):
        for arm in ("dopri-clipped", "dopri-sampled", "rodas-sequential-full", "rodas-sequential-sampled", "rodas-fast-full", "rodas-prepared-full"):
            diagnostic.append({"case": "H01", "rtol": 1e-8, "q": q, "lifecycle": "fresh", "arm": arm})
    for life in ("fresh", "reuse"):
        diagnostic.append({"case": "H01", "rtol": 1e-8, "q": 2, "lifecycle": life, "arm": "ark43-sampled"})
    for cfg in diagnostic:
        for rep in range(3):
            run(cfg | {"mode": "plain"}, "route_diagnostic", repeat=rep)
        for mode in ("callbacks", "allocation"):
            run(cfg | {"mode": mode}, "route_audit")
    audit_results = []
    for row in rows:
        if row["mode"] == "plain":
            continue
        matches = [r for r in rows if r["mode"] == "plain" and all(r[k] == row[k] for k in ("case", "arm", "rtol", "q", "lifecycle"))
                   and r["independent_validation"]["valid"]]
        target = matches[-1] if matches else None
        parity = bool(target and row["independent_validation"]["valid"] and
                      row["independent_validation"]["state_clock_sha256_binary64"] == target["independent_validation"]["state_clock_sha256_binary64"]
                      and row.get("work") == target.get("work")
                      and all(row.get(k) == target.get(k) for k in ("attempts", "accepted", "rejected", "api_receipt")))
        audit_results.append({"audit": row["run_id"], "plain": target["run_id"] if target else None, "state_work_API_parity": parity})
    pair_results, strata = summarize_pairs(rows, pairs)
    summary = {"schema": "vigilode-profile-policy-003-results-v1",
               "status": "verified" if all(r["independent_validation"]["valid"] for r in rows)
                         and all(r["state_work_API_parity"] for r in audit_results)
                         and all(p["all_records_valid"] and (p["bitwise_state_work_parity"] or not p["bitwise_state_work_parity_required"]) for p in pair_results) else "findings",
               "counts": {"native_runs": len(rows), "primary_plain": sum(r["kind"] == "primary" for r in rows),
                          "valid_native_runs": sum(r["independent_validation"]["valid"] for r in rows),
                          "callback_audits": sum(r["mode"] == "callbacks" for r in rows),
                          "allocation_audits": sum(r["mode"] == "allocation" for r in rows),
                          "raw_stdout_stderr_bytes": total_bytes},
               "fixture_checks": fixture_checks, "pairs": pair_results, "strata": strata,
               "instrumentation_parity": audit_results,
               "failures": [{"run_id": r["run_id"], "failures": r["independent_validation"]["failures"]} for r in rows if not r["independent_validation"]["valid"]],
               "non_claims": ["No production/default method change", "No universal speed ranking", "No new original-G0 pass", "Proxy error is empirical, not certified", "Shared host; SMT sibling not reserved", "No foreign allocator or peak live memory measurement"]}
    dump(output / "RESULTS.json", summary)
    print(json.dumps({"status": summary["status"], "counts": summary["counts"], "admitted_pairs": sum(p["timing_admitted"] for p in pair_results), "strata": strata}), flush=True)
    return 0 if summary["status"] == "verified" else 2


if __name__ == "__main__":
    raise SystemExit(main())
