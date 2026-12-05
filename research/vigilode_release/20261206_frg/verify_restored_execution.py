#!/usr/bin/env python3
"""Run finite native consumers from the verified archive, without Git provenance."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import time


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--restored", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target", type=Path, required=True)
    args = parser.parse_args()
    root = args.restored.resolve()
    archive = args.archive.resolve()
    assert root.is_dir() and not (root / ".git").exists()
    assert not args.output.exists() and not args.target.exists()
    receipt = json.loads(archive.with_name(archive.name + ".receipt.json").read_text())
    manifest_path = root / "SOURCE_MANIFEST.json"
    assert digest(archive) == receipt["archive_sha256"]
    assert digest(manifest_path) == receipt["manifest_sha256"]
    manifest = json.loads(manifest_path.read_text())
    assert manifest["source_commit"] == receipt["source_commit"]
    fixture = "research/rnext04_laguerre_admission_20261003/cases.json"
    assert fixture in manifest["files"] and (root / fixture).is_file()

    def changed_inputs():
        return [name for name, item in manifest["files"].items()
                if not (root / name).is_file() or digest(root / name) != item["sha256"]]

    assert not changed_inputs(), "extracted payload differs before execution"
    args.output.mkdir(parents=True)
    args.target.mkdir(parents=True)
    fixed = dict(CARGO_BUILD_JOBS="2", RUST_TEST_THREADS="1", RAYON_NUM_THREADS="1",
                 OMP_NUM_THREADS="1", OPENBLAS_NUM_THREADS="1", MKL_NUM_THREADS="1",
                 CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(args.target.resolve()),
                 CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0")
    previous = Path("/home/cosmosapjw/vigilode-preserved/20261205-full-release-gate")
    for key, leaf in [("CARGO_HOME", "cargo_home"), ("RUSTUP_HOME", "rustup")]:
        if (previous / leaf).is_dir():
            fixed[key] = str(previous / leaf)
    environment = os.environ.copy()
    environment.update(fixed)
    for key in ["PY01_COMPONENTS", "PY02_PLANS"]:
        environment.pop(key, None)
    result = dict(schema="vigilode.frg-restored-native-execution.v1",
                  source_commit=receipt["source_commit"], source_tree=receipt["source_tree"],
                  archive=str(archive), archive_sha256=receipt["archive_sha256"],
                  manifest_sha256=receipt["manifest_sha256"], restored=str(root),
                  runtime_fixture=dict(path=fixture, sha256=digest(root / fixture)),
                  env=fixed, removed_env=["PY01_COMPONENTS", "PY02_PLANS"],
                  dependency_policy="Cached toolchain/dependencies reused offline; not bundled in archive",
                  provenance_authority="External archive receipt and SOURCE_MANIFEST, not exporter Git fields",
                  exporter_git_limitation="Outside Git, existing exporter source_commit may be empty and tree_clean is not a provenance witness",
                  started_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
                  status="RUNNING", commands=[])
    for command in [["rustc", "--version"], ["cargo", "--version"]]:
        result[command[0]] = subprocess.check_output(command, cwd=root, env=environment, text=True).strip()
    result_path = args.output / "RESTORE_EXECUTION.json"

    def save():
        result_path.write_text(json.dumps(result, indent=2) + "\n")

    def run(label, command, budget):
        row = dict(label=label, argv=command, cwd=str(root), budget_seconds=budget)
        log_paths = {kind: args.output / (label + "." + kind) for kind in ["stdout.log", "stderr.log"]}
        start = time.monotonic()
        with log_paths["stdout.log"].open("xb") as out, log_paths["stderr.log"].open("xb") as err:
            process = subprocess.Popen(command, cwd=root, env=environment,
                                       stdout=out, stderr=err, start_new_session=True)
            timeout = False
            try:
                code = process.wait(timeout=budget)
            except subprocess.TimeoutExpired:
                timeout = True
                os.killpg(process.pid, signal.SIGTERM)
                try:
                    code = process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(process.pid, signal.SIGKILL)
                    code = process.wait(timeout=5)
        row.update(exit_code=code, timed_out=timeout, wall_seconds=time.monotonic() - start)
        for kind, path in log_paths.items():
            row[kind] = dict(path=str(path.resolve()), bytes=path.stat().st_size, sha256=digest(path))
        result["commands"].append(row)
        save()
        print(json.dumps({k: row[k] for k in ["label", "exit_code", "timed_out", "wall_seconds"]}), flush=True)
        if code != 0 or timeout:
            raise RuntimeError("native restoration command failed: " + label)
        return log_paths

    try:
        logs = run("BUILD_EXPORTERS", ["cargo", "test", "--profile", "measurement", "--locked",
                    "-p", "rodas5p-core", "--test", "laguerre_component_export",
                    "--test", "laguerre_adjoint_holdout", "--no-run", "--message-format=json"], 600)
        binaries = {}
        for line in logs["stdout.log"].read_text().splitlines():
            try:
                item = json.loads(line)
            except json.JSONDecodeError:
                continue
            if item.get("reason") == "compiler-artifact" and item.get("executable"):
                name = item["target"]["name"]
                if name in ["laguerre_component_export", "laguerre_adjoint_holdout"]:
                    binaries[name] = Path(item["executable"])
        assert set(binaries) == {"laguerre_component_export", "laguerre_adjoint_holdout"}
        result["exporter_binaries"] = {k: dict(path=str(v), sha256=digest(v), bytes=v.stat().st_size)
                                       for k, v in binaries.items()}
        for name, selector in [("laguerre_component_export", "export_components"),
                               ("laguerre_adjoint_holdout", "plan_only")]:
            run("RUN_" + selector, [str(binaries[name]), "--ignored", "--exact", selector,
                                    "--nocapture", "--test-threads=1"], 60)
        run("DENSE_CACHE_REGRESSIONS", ["cargo", "test", "--profile", "measurement", "--locked",
            "-p", "vigilode", "--lib", "dense_cache_regressions", "--", "--nocapture",
            "--test-threads=1"], 600)
        result["payload_changes_after_execution"] = changed_inputs()
        assert not result["payload_changes_after_execution"]
        result["status"] = "PASS_BOUNDED_RESTORED_CONSUMERS"
    except Exception as error:
        result["status"] = "FAILED_OR_INCOMPLETE"
        result["failure"] = repr(error)
        result["payload_changes_after_execution"] = changed_inputs()
    finally:
        result["finished_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        save()
    print(json.dumps({"status": result["status"], "receipt": str(result_path.resolve())}), flush=True)
    if result["status"] != "PASS_BOUNDED_RESTORED_CONSUMERS":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
