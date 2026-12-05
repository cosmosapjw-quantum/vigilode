#!/usr/bin/env python3
"""Bounded release evidence for two frozen IMEX-5 comparisons.

No solver qualification or automatic learning. Preserve original W1--W6 bytes.
Workflow: freeze-source; external root-owned build; build-receipt; run; verify.
All output paths must be new. verify is read-only and needs no native binary.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import random
import re
import resource
import statistics
import struct
import subprocess
import sys
import time

SCHEMA = "vigilode.release.raw-paired-observation.v1"
BASELINE = "f02d91fdcac409914fcef4bf66651e83559d8b45"
THREADS = {key: "1" for key in (
    "OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "MKL_NUM_THREADS",
    "RAYON_NUM_THREADS", "NUMEXPR_NUM_THREADS", "VECLIB_MAXIMUM_THREADS")}
PAIR_SETTINGS = [
    ("c1_imex5_equal_step", "w6-ss03-cc02", "ss-seed", 3e-6, 1e-4,
     "forbidden", "fixed_L_split_imex_ark43_requested_dense"),
    ("c2_imex5_aggregation_regression", "w6-rl02-dd12", "rl-seed", 1e-6, 1e-6,
     "split_L_plus_nonlinear_jvp", "fixed_L_split_imex_rodas5p_requested_dense"),
]
PLAN_SCHEMA = "vigilode.release.fixed-pair-plan.v1"
SOURCE_SCHEMA = "vigilode.release.workspace-source.v1"
BUILD_SCHEMA = "vigilode.release.build-receipt.v1"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"),
                      ensure_ascii=False, allow_nan=False).encode()


def identity(value):
    return hashlib.sha256(canonical(value)).hexdigest()


def sha_file(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def load_json(path):
    def bad_constant(value):
        raise ValueError("nonfinite JSON constant: " + value)
    return json.loads(Path(path).read_text(), parse_constant=bad_constant)


def utc_now():
    return dt.datetime.now(dt.timezone.utc).isoformat()


def parse_time(value):
    result = dt.datetime.fromisoformat(value)
    require(result.tzinfo is not None, "UTC offset required")
    return result


def finite(value, nonnegative=False, positive=False):
    return (isinstance(value, (float, int)) and not isinstance(value, bool)
            and math.isfinite(value) and (not nonnegative or value >= 0)
            and (not positive or value > 0))


def write_new(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, indent=2, sort_keys=True,
                  ensure_ascii=False, allow_nan=False)
        stream.write("\n")


def contained(root, relative):
    require(isinstance(relative, str) and not Path(relative).is_absolute(),
            "artifact path must be relative")
    result = (Path(root) / relative).resolve()
    require(result.is_relative_to(Path(root).resolve()), "artifact path escapes run")
    return result


def read_command(argv, root):
    return subprocess.check_output(argv, cwd=root, text=True).strip()


def source_files(root):
    """Workspace build inputs plus literal include!/#[path] dependencies; no target dirs.

    The receipt explicitly does not claim a hermetic registry/toolchain build.
    Cargo.lock, toolchain versions, exact command/env/log and native bytes are
    separately preserved. Literal compile-time data outside the repo is refused.
    """
    root = Path(root).resolve()
    raw = subprocess.check_output(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"],
        cwd=root)
    names = set()
    for item in raw.decode().split("\0"):
        if not item:
            continue
        p = Path(item)
        if (p.parts[0] in ("crates", "src", ".cargo")
                or item in ("Cargo.toml", "Cargo.lock", "build.rs")
                or item.startswith("rust-toolchain")):
            if (root / item).is_file():
                names.add(item)
    # The fixed experiment's reference is runtime input, and H2 is include_str!.
    names.update(("research/vigilode_rdi/H0/REFERENCES.json",
                  "research/vigilode_rdi/H2/REFERENCES.json"))
    pending = [root / name for name in names if name.endswith(".rs")]
    seen = set()
    pattern = re.compile(r'include(?:_str|_bytes)?!\s*\(\s*"([^"]+)"')
    path_attribute = re.compile(r'#\s*\[\s*path\s*=\s*"([^"]+)"\s*\]')
    while pending:
        source = pending.pop()
        if source in seen:
            continue
        seen.add(source)
        text = source.read_text(errors="replace")
        for rel in pattern.findall(text) + path_attribute.findall(text):
            included = (source.parent / rel).resolve()
            require(included.is_relative_to(root),
                    "compile-time include outside source tree: " + str(included))
            require(included.is_file(), "missing compile-time include: " + str(included))
            names.add(str(included.relative_to(root)))
            if included.suffix == ".rs":
                pending.append(included)
    require("Cargo.toml" in names and any(x.endswith(".rs") for x in names),
            "not a Rust workspace")
    return {name: sha_file(root / name) for name in sorted(names)}


def freeze_source(root, out):
    root = Path(root).resolve()
    files = source_files(root)
    write_new(out, {
        "schema": SOURCE_SCHEMA, "frozen_utc": utc_now(),
        "git_head_at_freeze": read_command(["git", "rev-parse", "HEAD"], root),
        "git_tree_at_freeze": read_command(["git", "rev-parse", "HEAD^{tree}"], root),
        "workspace_source_sha256": identity(files), "files": files,
        "identity_scope": "workspace build inputs, literal includes and path attributes",
        "hermetic_dependency_toolchain_claim": False,
        "rustc": read_command(["rustc", "--version"], root),
        "cargo": read_command(["cargo", "--version"], root),
    })


def check_snapshot(snapshot):
    require(snapshot.get("schema") == SOURCE_SCHEMA, "source snapshot schema")
    require(identity(snapshot["files"]) == snapshot["workspace_source_sha256"],
            "source snapshot fingerprint mismatch")


def verify_source(root, snapshot):
    check_snapshot(snapshot)
    require(source_files(root) == snapshot["files"],
            "stale workspace source fingerprint")


def make_build_receipt(root, source_path, execution_path, binary, alloc_binary, out):
    """Root supplies a real execution receipt after a build that starts after freeze.

    Execution JSON fields: command(list[str]), cwd, started_utc, finished_utc,
    exit_code, environment(dict), log_path. One cargo invocation may build both
    examples. Fresh target/binaries are required (mtime >= recorded start).
    """
    root = Path(root).resolve()
    snapshot, execution = load_json(source_path), load_json(execution_path)
    verify_source(root, snapshot)
    require(execution.get("exit_code") == 0, "build did not exit zero")
    require(Path(execution["cwd"]).resolve() == root, "build cwd mismatch")
    require(isinstance(execution.get("command"), list)
            and execution["command"]
            and all(isinstance(x, str) for x in execution["command"]),
            "exact build argv required")
    require(isinstance(execution.get("environment"), dict), "build environment required")
    start, end = map(parse_time, (execution["started_utc"], execution["finished_utc"]))
    require(parse_time(snapshot["frozen_utc"]) <= start <= end <= parse_time(utc_now()),
            "build must follow source freeze")
    log_path = Path(execution["log_path"]).resolve()
    require(log_path.is_file(), "build log missing")
    binaries = {}
    for role, path in (("plain", binary), ("allocation", alloc_binary)):
        path = Path(path).resolve()
        require(path.is_file() and os.access(path, os.X_OK), "native binary missing")
        require(path.stat().st_mtime >= start.timestamp(),
                "binary predates build start; use a fresh target directory")
        binaries[role] = {"path": str(path), "sha256": sha_file(path)}
    write_new(out, {
        "schema": BUILD_SCHEMA, "created_utc": utc_now(),
        "source_snapshot": snapshot,
        "source_snapshot_file_sha256": sha_file(source_path),
        "build_execution": execution, "build_execution_file_sha256": sha_file(execution_path),
        "build_log_sha256": sha_file(log_path), "binaries": binaries,
        "provenance": "pre/post workspace source identity plus root-recorded successful build",
        "hermetic_dependency_toolchain_claim": False,
    })


def default_plan():
    case = {
        "name": "IMEX-5", "n": 512, "tf": 0.2,
        "times": [0.2 * k / 10.0 for k in range(11)],
        "reference_path": "research/vigilode_rdi/H0/REFERENCES.json",
        "case_source_path": "crates/vigilode/examples/imex_adversarial_bench/cases.rs",
        "output_mode": "requested_samples_only", "retained_segments": 0,
        "output_can_clip_steps": False,
        "norm": "requested_time_max_rel_l2_floor_1e-30",
        "timing_scope": "solver_setup_integration_requested_output",
    }
    return {
        "schema": PLAN_SCHEMA, "candidate_version": "0.3.0-exp.2",
        "baseline_commit": BASELINE, "split": "diagnostic",
        "timing_authority": "diagnostic_only", "eligible_learning": False,
        "case": case, "warmups": 3, "blocks": 15,
        "bootstrap_draws": 10000, "bootstrap_seed": 20261204,
        "per_run_timeout_seconds": 120, "total_wall_seconds": 180,
        "memory_limit_bytes": 8 * 1024**3, "cpu": 0, "threads": THREADS,
        "pairs": [{
            "id": pid, "candidate": candidate, "baseline": baseline,
            "candidate_rtol": rtol, "baseline_rtol": rtol, "target": target,
            "lifecycle": "fresh", "derivative_permission": permission,
            "equations": equations, "interior_control": "off",
            "cache_policy": "every-change",
        } for pid, candidate, baseline, rtol, target, permission, equations in PAIR_SETTINGS],
        "claim": "bounded raw-pair preservation and source execution check; no global speed claim",
    }


def validate_plan(plan):
    require(plan == default_plan(), "plan differs from the two frozen bounded comparisons")


def load_reference(document, case):
    entry = document["cases"][case["name"]]
    require(finite(entry["proxy"], nonnegative=True), "nonfinite reference proxy")
    states = entry["reference"]
    validate_states(states, case["times"], case["n"])
    return states, float(entry["proxy"])


def validate_states(states, times, n):
    require(isinstance(states, list) and len(states) == len(times), "state clock count mismatch")
    require(all(isinstance(row, list) and len(row) == n for row in states),
            "state dimension mismatch (no zip truncation)")
    require(all(finite(x) for row in states for x in row), "nonfinite state")


def relative_errors(states, refs):
    require(len(states) == len(refs) and len(states) > 0, "reference clock mismatch")
    values = []
    for a, b in zip(states, refs):
        require(len(a) == len(b), "reference dimension mismatch")
        error = math.hypot(*(x-y for x, y in zip(a, b))) / max(math.hypot(*b), 1e-30)
        require(finite(error, nonnegative=True), "nonfinite error")
        values.append(error)
    return values


def physical_hash(times, states):
    h = hashlib.sha256(struct.pack("<QQ", len(times), len(states[0])))
    for t, row in zip(times, states):
        h.update(struct.pack("<d", t))
        h.update(struct.pack("<" + "d" * len(row), *row))
    return h.hexdigest()


def float_bits_equal(a, b):
    return len(a) == len(b) and all(struct.pack("<d", x) == struct.pack("<d", y)
                                  for x, y in zip(a, b))


def validate_native(doc, plan, pair, role, mode, reference):
    case = plan["case"]
    expected = {
        "schema": "vigilode-evo-wave06-run-v1", "status": "success",
        "case": case["name"], "split": "train", "arm": pair[role],
        "mode": mode, "lifecycle": pair["lifecycle"], "rtol": pair[role + "_rtol"],
        "atol": .01 * pair[role + "_rtol"], "n": case["n"], "T": case["tf"],
        "allocation_binary": mode == "allocation", "max_attempts": 10000,
    }
    require(all(doc.get(k) == v for k, v in expected.items()), "native input/status mismatch")
    contract = {
        "equations": pair["equations"], "derivative_permission": pair["derivative_permission"],
        "interior_control": pair["interior_control"], "cache_policy": pair["cache_policy"],
        "setup_policy": "included_fresh", "norm": case["norm"],
        "timing_authority": "diagnostic_only",
    }
    require(doc.get("contract_metadata") == contract, "permission/output contract mismatch")
    measured = doc["measured"]
    times, states = measured["actual_output_times"], measured["states"]
    require(isinstance(times, list) and all(finite(x) for x in times), "nonfinite output clock")
    require(float_bits_equal(times, case["times"]), "requested clock bytes mismatch")
    validate_states(states, times, case["n"])
    refs, proxy = load_reference(reference, case)
    errors = relative_errors(states, refs)
    require(errors[0] <= max(proxy, 1e-14), "initial state mismatch")
    native = measured["native"]
    require(native.get("success") is True and native.get("final_time") == case["tf"],
            "incomplete final time")
    require(native.get("output_clipped_steps") == 0, "output clipped adaptive steps")
    work = native["work"]
    require(isinstance(work, dict) and work and all(finite(v, nonnegative=True)
                for v in work.values()), "nonfinite or missing work")
    require(work.get("jacobian_builds") == 0, "unexpected explicit Jacobian")
    if pair["derivative_permission"] == "forbidden":
        require(work.get("jvp_calls") == 0 and work.get("ft_calls") == 0,
                "forbidden derivative work")
    seconds = doc["phases"]["solver_seconds"]
    require(finite(seconds, positive=True), "invalid plain timing")
    phase_sum = (doc["phases"]["caller_setup"]["seconds"]
                 + measured["phases"]["integration_api"]["seconds"]
                 + measured["phases"]["post_output"]["seconds"])
    require(finite(phase_sum, positive=True) and math.isclose(seconds, phase_sum, rel_tol=1e-12),
            "setup/integration/output timing scope mismatch")
    audit = None
    if mode == "callbacks":
        require(measured["callback_audit"]["exclusive_accounting_valid"] is True,
                "callback accounting failed")
    if mode == "allocation":
        audit = measured["phases"]["integration_api"]["rust_allocation"]
        require(isinstance(audit, dict) and finite(audit.get("alloc_calls"), nonnegative=True)
                and finite(audit.get("realloc_calls"), nonnegative=True), "allocation audit missing")
    return {
        "seconds": seconds, "error": max(errors), "proxy": proxy,
        "physical_sha256": physical_hash(times, states), "work_sha256": identity(work),
        "work": work, "allocation": audit,
    }


def error_match(candidate_error, baseline_error, proxy, target):
    from fractions import Fraction
    require(all(finite(x, nonnegative=True) for x in
                (candidate_error, baseline_error, proxy)), "nonfinite match error")
    require(finite(target, positive=True), "invalid target")
    ce, be, p, t = map(Fraction, (candidate_error, baseline_error, proxy, target))
    if p > t/100 or max(ce, be) + p > t:
        return {"matched": False, "reason": "target_or_proxy_not_attained"}
    lo, hi = min(ce, be)-p, max(ce, be)+p
    if lo <= 0 or hi / lo > Fraction(5, 4):
        return {"matched": False, "reason": "not_same_error_1.25"}
    return {"matched": True, "error_ratio_upper": float(hi/lo)}


def paired_statistics(raw_pairs, draws=10000, seed=20261204):
    require(len(raw_pairs) == 15, "15 actual paired blocks required")
    require([x["block"] for x in raw_pairs] == list(range(15)), "block population mismatch")
    for j, pair in enumerate(raw_pairs):
        require(pair["order"] == (["candidate", "baseline"] if j % 2 == 0
                                   else ["baseline", "candidate"]), "AB/BA order mismatch")
        require(finite(pair["candidate_seconds"], positive=True)
                and finite(pair["baseline_seconds"], positive=True), "nonfinite paired timing")
    logs = [math.log(x["baseline_seconds"]/x["candidate_seconds"]) for x in raw_pairs]
    rng = random.Random(seed)
    samples = sorted(statistics.median([logs[rng.randrange(15)] for _ in range(15)])
                     for _ in range(draws))
    return {
        "n_pairs": 15, "median_log_speedup": statistics.median(logs),
        "median_speedup": math.exp(statistics.median(logs)),
        "candidate_median_seconds": statistics.median(x["candidate_seconds"] for x in raw_pairs),
        "baseline_median_seconds": statistics.median(x["baseline_seconds"] for x in raw_pairs),
        "ci95_speedup": [math.exp(samples[int(.025*draws)]),
                         math.exp(samples[int(.975*draws)])],
        "bootstrap_draws": draws, "bootstrap_seed": seed,
        "ci_scope": "unadjusted descriptive percentile bootstrap on one bounded pair",
    }


def admit_for_release(row, expected_identity):
    """Admission is diagnostic evidence only, never solver promotion or training."""
    require(row.get("schema") == SCHEMA, "legacy_or_summary_only_not_raw_evidence")
    require(row.get("identity") == expected_identity, "stale provenance fingerprint")
    raw = row.get("raw_pairs", [])
    require(row.get("n_pairs") == 15 and len(raw) == 15, "n_pairs/raw population mismatch")
    for pair in raw:
        for role in ("candidate", "baseline"):
            for suffix in ("receipt_sha256", "stdout_sha256"):
                digest = pair.get(role + "_" + suffix)
                require(isinstance(digest, str) and re.fullmatch("[0-9a-f]{64}", digest),
                        "raw pair provenance missing")
    computed = paired_statistics(raw)
    require(all(row.get(k) == v for k, v in computed.items()), "paired statistic replay mismatch")
    rechecked_match = error_match(row["candidate_error"], row["baseline_error"],
                                  row["reference_proxy"], row["target"])
    require(row.get("match") == rechecked_match and rechecked_match["matched"],
            "error matching gate failed")
    require(row.get("timing_authority") == "diagnostic_only"
            and row.get("eligible_learning") is False, "qualification inflation")
    return {"status": "bounded_raw_pair_admitted", "eligible_learning": False,
            "production_promotion": False}


def schedule(plan):
    for pair in plan["pairs"]:
        for kind, count in (("warmup", plan["warmups"]), ("measured", plan["blocks"])):
            for block in range(count):
                roles = ["candidate", "baseline"] if block % 2 == 0 else ["baseline", "candidate"]
                for role in roles:
                    yield pair, kind, block, role, "plain"
        for mode in ("callbacks", "allocation"):
            for role in ("candidate", "baseline"):
                yield pair, "audit", 0, role, mode


def run_identity(plan, build, reference_hash, harness_hash):
    return {
        "workspace_source_sha256": build["source_snapshot"]["workspace_source_sha256"],
        "source_git_head_at_freeze": build["source_snapshot"]["git_head_at_freeze"],
        "binary_sha256": {k: v["sha256"] for k, v in build["binaries"].items()},
        "reference_sha256": reference_hash, "plan_sha256": identity(plan),
        "harness_sha256": harness_hash, "case_sha256": identity(plan["case"]),
        "output_sha256": identity({k: plan["case"][k] for k in (
            "n", "tf", "times", "output_mode", "retained_segments",
            "output_can_clip_steps", "norm", "timing_scope")}),
        "permissions_sha256": identity([{k: p[k] for k in (
            "id", "derivative_permission", "equations", "interior_control",
            "cache_policy", "lifecycle")} for p in plan["pairs"]]),
    }


def memory_cap():
    resource.setrlimit(resource.RLIMIT_AS, (8 * 1024**3, 8 * 1024**3))


def recompute_run(directory):
    directory = Path(directory)
    plan = load_json(directory / "PLAN.json")
    validate_plan(plan)
    build = load_json(directory / "BUILD_RECEIPT.json")
    require(build["schema"] == BUILD_SCHEMA, "build receipt schema")
    check_snapshot(build["source_snapshot"])
    reference = load_json(directory / "REFERENCE.json")
    invariant = load_json(directory / "INVARIANTS.json")
    expected_identity = run_identity(plan, build, sha_file(directory / "REFERENCE.json"),
                                     sha_file(directory / "HARNESS.py"))
    require(invariant["identity"] == expected_identity, "run provenance fingerprint mismatch")
    require(sha_file(directory / "BUILD.log") == build["build_log_sha256"], "build log hash mismatch")
    receipts = [json.loads(line) for line in (directory / "RAW_RUNS.jsonl").read_text().splitlines()]
    expected_schedule = list(schedule(plan))
    require(len(receipts) == len(expected_schedule), "missing or extra raw observations")
    validated = {}
    arm_signatures = {}
    for serial, (receipt, item) in enumerate(zip(receipts, expected_schedule)):
        pair, kind, block, role, mode = item
        require(receipt["serial"] == serial and receipt["pair_id"] == pair["id"]
                and receipt["kind"] == kind and receipt["block"] == block
                and receipt["role"] == role and receipt["mode"] == mode, "run schedule changed")
        require(receipt["identity"] == expected_identity, "per-run provenance mismatch")
        require(receipt["exit_code"] == 0 and receipt["status"] == "completed", "failed native observation")
        binary_role = "allocation" if mode == "allocation" else "plain"
        command = ["taskset", "-c", str(plan["cpu"]), build["binaries"][binary_role]["path"],
                   "run", plan["case"]["name"], pair[role], mode, pair["lifecycle"],
                   format(pair[role + "_rtol"], ".12g")]
        require(receipt["command"] == command, "native argv mismatch")
        require(receipt["threads"] == THREADS, "per-run thread contract mismatch")
        for field in ("stdout", "stderr"):
            require(sha_file(contained(directory, receipt[field + "_path"])) == receipt[field + "_sha256"],
                    field + " artifact hash mismatch")
        doc = load_json(contained(directory, receipt["stdout_path"]))
        result = validate_native(doc, plan, pair, role, mode, reference)
        key = (pair["id"], role)
        sig = (result["physical_sha256"], result["work_sha256"])
        if key in arm_signatures:
            require(arm_signatures[key] == sig, "numerical/work drift between repeated or audited runs")
        arm_signatures[key] = sig
        validated[(pair["id"], kind, block, role, mode)] = (receipt, result)
    reports = []
    for pair in plan["pairs"]:
        raw = []
        for block in range(plan["blocks"]):
            entry = {"block": block, "order": ["candidate", "baseline"] if block % 2 == 0
                     else ["baseline", "candidate"]}
            for role in ("candidate", "baseline"):
                receipt, result = validated[(pair["id"], "measured", block, role, "plain")]
                entry.update({
                    role + "_seconds": result["seconds"],
                    role + "_receipt_sha256": identity(receipt),
                    role + "_stdout_sha256": receipt["stdout_sha256"],
                })
            raw.append(entry)
        c = validated[(pair["id"], "measured", 0, "candidate", "plain")][1]
        b = validated[(pair["id"], "measured", 0, "baseline", "plain")][1]
        match = error_match(c["error"], b["error"], c["proxy"], pair["target"])
        row = {
            "schema": SCHEMA, "pair_id": pair["id"], "identity": expected_identity,
            "case": plan["case"]["name"], "candidate": pair["candidate"],
            "baseline": pair["baseline"], "target": pair["target"],
            "candidate_rtol": pair["candidate_rtol"], "baseline_rtol": pair["baseline_rtol"],
            "lifecycle": pair["lifecycle"], "derivative_permission": pair["derivative_permission"],
            "timing_scope": plan["case"]["timing_scope"],
            "candidate_error": c["error"], "baseline_error": b["error"],
            "reference_proxy": c["proxy"], "reference_proxy_kind": "empirical disagreement, not certified bound",
            "match": match, "raw_pairs": raw,
            "candidate_work": c["work"], "baseline_work": b["work"],
            "candidate_physical_sha256": c["physical_sha256"],
            "baseline_physical_sha256": b["physical_sha256"],
            "allocation_audits": {role: validated[(pair["id"], "audit", 0, role, "allocation")][1]["allocation"]
                                  for role in ("candidate", "baseline")},
            "timing_authority": "diagnostic_only", "eligible_learning": False,
            **paired_statistics(raw, plan["bootstrap_draws"], plan["bootstrap_seed"]),
        }
        if match["matched"]:
            row["admission"] = admit_for_release(row, expected_identity)
        else:
            row["admission"] = {"status": "unmatched_preserved", "eligible_learning": False,
                                "production_promotion": False}
        reports.append(row)
    return {
        "schema": "vigilode.release.bounded-pair-report.v1",
        "status": "raw_evidence_verified", "pairs": reports,
        "raw_observations": len(receipts), "measured_observations": 60,
        "warmup_observations": 12, "separate_audit_observations": 8,
        "timing_authority": "diagnostic_only", "eligible_learning": False,
        "production_promotion": False, "general_solver_qualification": False,
    }


def run_benchmark(root, plan_path, build_path, out):
    root, out = Path(root).resolve(), Path(out).resolve()
    plan, build = load_json(plan_path), load_json(build_path)
    validate_plan(plan)
    require(build.get("schema") == BUILD_SCHEMA, "build receipt schema")
    verify_source(root, build["source_snapshot"])
    for binary in build["binaries"].values():
        require(sha_file(binary["path"]) == binary["sha256"], "binary changed after build receipt")
    reference_path = root / plan["case"]["reference_path"]
    reference_hash = sha_file(reference_path)
    require(reference_hash == build["source_snapshot"]["files"][plan["case"]["reference_path"]],
            "reference changed after build")
    out.mkdir(parents=True, exist_ok=False)
    (out / "raw").mkdir()
    # Keep exact input bytes and the exact evaluator source for offline replay.
    for name, source in (("PLAN.json", plan_path), ("BUILD_RECEIPT.json", build_path),
                         ("REFERENCE.json", reference_path), ("HARNESS.py", __file__),
                         ("BUILD.log", build["build_execution"]["log_path"])):
        (out / name).write_bytes(Path(source).read_bytes())
    invariant = {
        "identity": run_identity(plan, build, reference_hash, sha_file(__file__)),
        "host": {"platform": platform.platform(), "machine": platform.machine(),
                 "python": sys.version, "cpu_affinity": sorted(os.sched_getaffinity(0)),
                 "shared_host": True},
        "timing_authority": "diagnostic_only", "eligible_learning": False,
        "started_utc": utc_now(),
    }
    write_new(out / "INVARIANTS.json", invariant)
    start = time.monotonic()
    env = {**os.environ, **THREADS}
    try:
        with (out / "RAW_RUNS.jsonl").open("x", encoding="utf-8") as journal:
            for serial, (pair, kind, block, role, mode) in enumerate(schedule(plan)):
                remaining = plan["total_wall_seconds"] - (time.monotonic()-start)
                require(remaining > 0, "bounded run wall budget exhausted")
                binary_role = "allocation" if mode == "allocation" else "plain"
                command = ["taskset", "-c", str(plan["cpu"]), build["binaries"][binary_role]["path"],
                           "run", plan["case"]["name"], pair[role], mode, pair["lifecycle"],
                           format(pair[role + "_rtol"], ".12g")]
                started, t0 = utc_now(), time.monotonic()
                try:
                    proc = subprocess.run(command, cwd=root, env=env, capture_output=True,
                                          timeout=min(plan["per_run_timeout_seconds"], remaining),
                                          preexec_fn=memory_cap)
                    stdout, stderr = proc.stdout, proc.stderr
                    exit_code, status = proc.returncode, "completed"
                except subprocess.TimeoutExpired as exc:
                    stdout, stderr = exc.stdout or b"", exc.stderr or b""
                    exit_code, status = None, "timeout"
                stdout_path, stderr_path = f"raw/{serial:03d}.stdout.json", f"raw/{serial:03d}.stderr.log"
                (out / stdout_path).write_bytes(stdout)
                (out / stderr_path).write_bytes(stderr)
                receipt = {
                    "serial": serial, "pair_id": pair["id"], "kind": kind, "block": block,
                    "role": role, "mode": mode, "command": command, "threads": THREADS,
                    "identity": invariant["identity"], "started_utc": started,
                    "finished_utc": utc_now(), "process_wall_seconds": time.monotonic()-t0,
                    "exit_code": exit_code, "status": status,
                    "stdout_path": stdout_path, "stdout_sha256": sha_file(out/stdout_path),
                    "stderr_path": stderr_path, "stderr_sha256": sha_file(out/stderr_path),
                }
                journal.write(canonical(receipt).decode() + "\n")
                journal.flush()
                require(status == "completed" and exit_code == 0, "native failure preserved at " + stdout_path)
                validate_native(load_json(out/stdout_path), plan, pair, role, mode,
                                load_json(out/"REFERENCE.json"))
        verify_source(root, build["source_snapshot"])
        require(sha_file(__file__) == invariant["identity"]["harness_sha256"], "harness changed during run")
        for binary in build["binaries"].values():
            require(sha_file(binary["path"]) == binary["sha256"], "binary changed during run")
        require(sha_file(reference_path) == reference_hash, "reference changed during run")
        elapsed = time.monotonic()-start
        require(elapsed <= plan["total_wall_seconds"], "bounded run exceeded wall cap")
        report = recompute_run(out)
        write_new(out/"REPORT.json", report)
        write_new(out/"COMPLETION.json", {"status": "completed", "finished_utc": utc_now(),
                                          "native_campaign_wall_seconds": elapsed,
                                          "source_and_binary_unchanged_after": True})
        artifacts = {str(p.relative_to(out)): sha_file(p) for p in sorted(out.rglob("*")) if p.is_file()}
        write_new(out/"MANIFEST.json", {"schema": "vigilode.release.raw-archive.v1",
                                        "artifacts": artifacts})
        verify_run(out)
        require(time.monotonic()-start <= plan["total_wall_seconds"],
                "bounded run including replay exceeded wall cap")
    except Exception as exc:
        write_new(out/"FAILURE.json", {"status": "failed", "reason": str(exc),
                                       "finished_utc": utc_now(), "raw_evidence_preserved": True})
        raise
    return report


def verify_run(out):
    out = Path(out)
    manifest = load_json(out/"MANIFEST.json")
    require(manifest.get("schema") == "vigilode.release.raw-archive.v1", "archive schema")
    require(set(manifest["artifacts"]) == {str(p.relative_to(out)) for p in out.rglob("*")
            if p.is_file() and str(p.relative_to(out)) != "MANIFEST.json"}, "unmanifested or missing artifact")
    for relative, expected in manifest["artifacts"].items():
        require(sha_file(contained(out, relative)) == expected, "archive hash mismatch: " + relative)
    report = recompute_run(out)
    require(report == load_json(out/"REPORT.json"), "offline raw replay differs from report")
    completion = load_json(out/"COMPLETION.json")
    require(completion["source_and_binary_unchanged_after"] is True, "missing source after-check")
    return {"status": "verified", "pairs": len(report["pairs"]),
            "raw_observations": report["raw_observations"],
            "artifacts": len(manifest["artifacts"]),
            "timing_authority": "diagnostic_only", "eligible_learning": False}


def quarantine_legacy(path, out):
    records = [json.loads(line) for line in Path(path).read_text().splitlines() if line.strip()]
    verdicts = []
    for line, row in enumerate(records, 1):
        evaluation = row.get("evaluation", {})
        record = row.get("record", {})
        reason = "legacy_evidence_requires_its_original_verifier"
        if ("/wave06/" in record.get("evidence_path", "")
                or evaluation.get("n_pairs") == 1):
            reason = "historical_summary_only_no_raw_blocks"
        verdicts.append({"line": line, "observation_id": row.get("observation_id"),
                         "n_pairs": evaluation.get("n_pairs"), "reason": reason,
                         "release_learning_admitted": False})
    write_new(out, {"schema": "vigilode.release.legacy-admission.v1",
                    "source_path": str(Path(path).resolve()), "source_sha256": sha_file(path),
                    "rows": len(records), "admitted": 0, "quarantined": verdicts,
                    "historical_bytes_modified": False})


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    freeze = sub.add_parser("freeze-source")
    freeze.add_argument("--root", type=Path, required=True)
    freeze.add_argument("--out", type=Path, required=True)
    receipt = sub.add_parser("build-receipt")
    for name in ("root", "source", "execution", "binary", "alloc-binary", "out"):
        receipt.add_argument("--"+name, type=Path, required=True)
    run = sub.add_parser("run")
    for name in ("root", "plan", "build-receipt", "out"):
        run.add_argument("--"+name, type=Path, required=True)
    verify = sub.add_parser("verify")
    verify.add_argument("--run", type=Path, required=True)
    quarantine = sub.add_parser("admit-legacy")
    quarantine.add_argument("--ledger", type=Path, required=True)
    quarantine.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.command == "freeze-source":
        freeze_source(args.root, args.out)
    elif args.command == "build-receipt":
        make_build_receipt(args.root, args.source, args.execution, args.binary, args.alloc_binary, args.out)
    elif args.command == "run":
        report = run_benchmark(args.root, args.plan, args.build_receipt, args.out)
        print(json.dumps({"status": report["status"], "run": str(args.out),
                          "raw_observations": report["raw_observations"],
                          "pairs": [{"id": p["pair_id"], "admission": p["admission"],
                                     "median_speedup": p["median_speedup"],
                                     "ci95_speedup": p["ci95_speedup"]}
                                    for p in report["pairs"]]}, allow_nan=False))
    elif args.command == "verify":
        print(json.dumps(verify_run(args.run)))
    else:
        quarantine_legacy(args.ledger, args.out)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, KeyError, TypeError) as exc:
        print("BLOCKED: " + str(exc), file=sys.stderr)
        raise SystemExit(2)
