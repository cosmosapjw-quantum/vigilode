#!/usr/bin/env python3
"""Build and run the same development consumer in isolated before/after checkouts."""
import hashlib
import json
import math
import os
from pathlib import Path
import secrets
import shutil
import statistics
import struct
import subprocess
import sys

from verify_evidence import exact_keys, load, require, sha, validate

HERE = Path(__file__).resolve().parent
NAME = "rc_repair_compare"
MASS = "crates/rodas5p-integrators/src/stage_clients/mass_dense.rs"
EXAMPLE = f"crates/vigilode/examples/{NAME}.rs"


def bits(value):
    return struct.pack(">d", value).hex()


def git(source, *args):
    return subprocess.check_output(["git", "-C", source, *args], text=True).strip()


def bind(root, name, source, target, campaign, config):
    source_name = HERE.parents[2] / EXAMPLE
    example = Path(source) / EXAMPLE
    if example.exists():
        require(example.read_bytes() == source_name.read_bytes(), "consumer source mismatch")
    else:
        shutil.copyfile(source_name, example)
    head, tree = (git(source, "rev-parse", key) for key in ("HEAD", "HEAD^{tree}"))
    require(not git(source, "diff", "HEAD", "--", "crates", "Cargo.toml", "Cargo.lock"),
            "checkout has tracked code changes")
    if name == "before":
        require((head, tree) == (config["before_commit"], config["before_tree"]), "wrong old source")
    else:
        require(sha((Path(source) / MASS).read_bytes()) == config["after_mass_source_sha256"],
                "wrong candidate mass source")
        require(subprocess.run(["git", "-C", source, "merge-base", "--is-ancestor",
                                config["current_default_reference"], head]).returncode == 0,
                "candidate lacks Epoch-v3 cutover ancestry")
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    command = ["cargo", "+1.94.1", "build", "--locked", "--offline", "--profile", "measurement",
               "-p", "vigilode", "--message-format=json", "--example", NAME]
    runner = [sys.executable, "-B", str(HERE / "run_evidence.py")]
    original = root / f"{name}-cargo"
    subprocess.run([*runner, str(original), "600", *command], cwd=source, env=env, check=True)
    build = load((original / "receipt.json").read_bytes())
    artifact, = [a for a in build["artifacts"] if a["name"] == NAME and a["executable"]]
    binary = Path(artifact["executable"])
    require(artifact["source"] == str(example) and not artifact["fresh"], "consumer source not freshly compiled")
    fingerprint = artifact["sha256"][str(binary)]
    with binary.open("rb") as f:
        require(hashlib.file_digest(f, "sha256").hexdigest() == fingerprint, "executable hash mismatch")
    kept_binary = f"{name}.bin"
    shutil.copy2(binary, root / kept_binary)
    run_dir = root / f"{name}-run"
    argv = [str(root / kept_binary), campaign, name]
    (root / f"{name}.loadavg-before").write_bytes(Path("/proc/loadavg").read_bytes())
    subprocess.run([*runner, str(run_dir), "150", *argv], cwd=source, env=env, check=True)
    (root / f"{name}.loadavg-after").write_bytes(Path("/proc/loadavg").read_bytes())
    run = load((run_dir / "receipt.json").read_bytes())
    require(run["argv"] == argv and run["commit"] == head and run["tree"] == tree
            and run["executable_sha256"] == fingerprint
            and run["manifest_sha256"] == build["manifest_sha256"], "executed arm lacks build identity")

    def save(filename, data):
        raw = (json.dumps(data, indent=2) + "\n").encode()
        (root / filename).write_bytes(raw)
        return sha(raw)

    manifest = str((original / "sources.sha256").relative_to(root))
    common = {"campaign": campaign, "source_commit": head, "source_tree": tree,
              "source_manifest_sha256": build["manifest_sha256"], "source_path": artifact["source"],
              "test_binary": kept_binary, "binary_sha256": fingerprint}
    build_name = f"{name}.build.json"
    digest = save(build_name, dict(common, argv=command, fresh=artifact["fresh"], exit_code=0))
    log = str((run_dir / "stdout").relative_to(root))
    receipt = dict(common, label=name, argv=argv, log=log, log_sha256=run["stdout_sha256"],
                   build_receipt=build_name, build_receipt_sha256=digest, exit_code=0)
    receipt_name = f"{name}.receipt.json"
    return dict(receipt, build_argv=command, source_manifest=manifest, receipt=receipt_name,
                receipt_sha256=save(receipt_name, receipt))


def make_cells(config, source):
    # WorkRecord is a shared source contract on these two commits. Its integer
    # fields through the end of the struct are captured with serde.
    records = (Path(source) / "crates/vigilode/src/records.rs").read_text()
    work = records.split("pub struct WorkRecord {", 1)[1].split("\n}", 1)[0]
    lines = work.splitlines()
    fields, optional = [], []
    for previous, line in zip(lines, lines[1:]):
        if line.startswith("    pub ") and line.endswith("u64,"):
            group = optional if "skip_serializing_if" in previous else fields
            group.append(line.strip().split()[1].rstrip(":"))
    cells = {}
    for dense in (False, True):
        time = [i / 128 for i in range(129)] if dense else [0.0, 1.0]
        grid = [bits(t) for t in time]
        output = "retained_dense" if dense else "endpoint"
        before = ("rodas5p-sequential-dense-v2", "integrate_adaptive_dense_observed_with_" +
                  ("segments" if dense else "partial"))
        after = (("rodas5p-fast-client-dense-v1", "integrate_rodas5p_fast_client_dense_observed")
                 if dense else ("rodas5p-fast-client-v1", "integrate_rodas5p_fast_client_observed_with_atol"))
        for setup in (False, True):
            for rep in range(config["replicates_per_cell"]):
                key = f"{str(dense).lower()}/{str(setup).lower()}/{rep}"
                cells[key] = {"start": grid[0], "end": grid[-1], "grid": grid,
                              "dimension": config["dimension"], "counter_fields": fields,
                              "zero_omitted_counter_fields": optional,
                              "reference_bits": [[bits(math.exp(-t))] * config["dimension"] for t in time],
                              "error_band": config["error_band"][output],
                              "agreement": config["reference_agreement"][output],
                              "metadata": {"output": output, "interior_error": "Off",
                                           "jacobian_permission": "dense_explicit",
                                           "include_problem_setup": setup, "problem_reuse": not setup,
                                           "workspace_reuse": False, "post_solve_sampling_timed": False},
                              "routes": {name: dict(zip(("driver_id", "entry_point"), route))
                                         for name, route in (("before", before), ("after", after))}}
    return cells


def main():
    before, after, destination = sys.argv[1:]
    before, after = (str(Path(p).resolve(strict=True)) for p in (before, after))
    require(before != after, "separate checkouts are required")
    root = Path(destination).resolve()
    root.mkdir(parents=True)
    config = load((HERE / "COMPARISON_PLAN.json").read_bytes())
    campaign = "synthetic-dev-" + secrets.token_hex(8)
    cells = make_cells(config, after)
    arms = {name: bind(root, name, source, root / f"{name}-target", campaign, config)
            for name, source in (("before", before), ("after", after))}
    plan = {"mode": "comparison", "campaign": campaign, "arms": arms, "cells": cells}
    (root / "BOUND_PLAN.json").write_text(json.dumps(plan, separators=(",", ":")) + "\n")
    validate(plan, root)
    summarize(plan, root)


def summarize(plan, root):
    summary = {}
    for name, arm in plan["arms"].items():
        log = load((root / arm["log"]).read_bytes())
        rows = exact_keys(log["rows"], "cell", plan["cells"])
        summary[name] = {}
        for dense in ("false", "true"):
            for setup in ("false", "true"):
                g = [r for key, r in rows.items() if key.startswith(f"{dense}/{setup}/")]
                summary[name][f"{dense}/{setup}"] = {
                    "driver": g[0]["driver_id"], "entry_point": g[0]["entry_point"],
                    "achieved_error_max": max(r["error"] for r in g),
                    "median_seconds": statistics.median(r["seconds"] for r in g),
                    "setup_included": g[0]["include_problem_setup"], "output": g[0]["output"],
                }
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
