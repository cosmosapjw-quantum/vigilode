#!/usr/bin/env python3
"""Freshly compile and run bounded native consumers inside the extracted git-less
source archive for VIGILODE-OWNER-DECISIONS-20261206, verifying `CARGO_MANIFEST_DIR`
points inside the restored tree, Dual-Epoch v2 source baseline contracts pass without
`.git`, opt-in r=2 MOL contracts pass, and zero payload bytes change during execution."""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import time


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--restored", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--target", type=Path, required=True)
    parser.add_argument("--keep-target", action="store_true")
    args = parser.parse_args()

    root = args.restored.resolve()
    archive = args.archive.resolve()
    assert root.is_dir() and not (root / ".git").exists(), "restored tree must exist and be git-less"
    assert not args.output.exists() and not args.target.exists(), "output and target must be fresh"

    receipt = json.loads(archive.with_name(archive.name + ".receipt.json").read_text())
    manifest_path = root / "SOURCE_MANIFEST.json"
    assert digest(archive) == receipt["archive_sha256"]
    assert digest(manifest_path) == receipt["manifest_sha256"]
    manifest = json.loads(manifest_path.read_text())
    assert manifest["source_commit"] == receipt["source_commit"]

    fixture = "research/rnext04_laguerre_admission_20261003/cases.json"
    assert fixture in manifest["files"] and (root / fixture).is_file()

    def changed_inputs() -> list[str]:
        return [
            name
            for name, item in manifest["files"].items()
            if not (root / name).is_file() or digest(root / name) != item["sha256"]
        ]

    def unexpected_created_files() -> list[str]:
        expected = set(manifest["files"].keys()) | {"SOURCE_MANIFEST.json"}
        found = []
        for p in root.rglob("*"):
            if p.is_file():
                rel = p.relative_to(root).as_posix()
                if rel not in expected:
                    found.append(rel)
        return sorted(found)

    assert not changed_inputs(), "extracted payload differs before execution"
    args.output.mkdir(parents=True)
    args.target.mkdir(parents=True)

    fixed = {
        "CARGO_BUILD_JOBS": "2",
        "RUST_TEST_THREADS": "1",
        "RAYON_NUM_THREADS": "1",
        "OMP_NUM_THREADS": "1",
        "OPENBLAS_NUM_THREADS": "1",
        "MKL_NUM_THREADS": "1",
        "CARGO_NET_OFFLINE": "true",
        "CARGO_TARGET_DIR": str(args.target.resolve()),
        "CARGO_PROFILE_DEV_DEBUG": "0",
        "CARGO_PROFILE_TEST_DEBUG": "0",
    }
    environment = os.environ.copy()
    environment.update(fixed)
    for key in ["PY01_COMPONENTS", "PY02_PLANS"]:
        environment.pop(key, None)

    result: dict[str, object] = {
        "schema": "vigilode.owner-decisions-restored-native-execution.v1",
        "unit": "VIGILODE-OWNER-DECISIONS-20261206",
        "source_commit": receipt["source_commit"],
        "source_tree": receipt["source_tree"],
        "archive": str(archive),
        "archive_sha256": receipt["archive_sha256"],
        "manifest_sha256": receipt["manifest_sha256"],
        "restored": str(root),
        "git_dir_absent": not (root / ".git").exists(),
        "runtime_fixture": {"path": fixture, "sha256": digest(root / fixture)},
        "env": fixed,
        "removed_env": ["PY01_COMPONENTS", "PY02_PLANS"],
        "dependency_policy": "Offline cached Rust 1.94.1 toolchain and crates reused; not bundled in archive",
        "provenance_authority": "External archive receipt and SOURCE_MANIFEST, not exporter Git fields",
        "started_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "status": "RUNNING",
        "commands": [],
    }
    for command in [["rustc", "--version"], ["cargo", "--version"]]:
        result[command[0]] = subprocess.check_output(
            command, cwd=root, env=environment, text=True
        ).strip()
    result_path = args.output / "RESTORE_EXECUTION.json"

    def save() -> None:
        result_path.write_text(json.dumps(result, indent=2) + "\n")

    def run(label: str, command: list[str], budget: float) -> dict[str, Path]:
        row: dict[str, object] = {
            "label": label,
            "argv": command,
            "cwd": str(root),
            "budget_seconds": budget,
        }
        log_paths = {kind: args.output / f"{label}.{kind}" for kind in ["stdout.log", "stderr.log"]}
        start = time.monotonic()
        with log_paths["stdout.log"].open("xb") as out, log_paths["stderr.log"].open("xb") as err:
            process = subprocess.Popen(
                command, cwd=root, env=environment, stdout=out, stderr=err, start_new_session=True
            )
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
        row.update(exit_code=code, timed_out=timeout, wall_seconds=round(time.monotonic() - start, 6))
        for kind, path in log_paths.items():
            row[kind] = {
                "path": str(path.resolve()),
                "bytes": path.stat().st_size,
                "sha256": digest(path),
            }
        result["commands"].append(row)
        save()
        print(
            json.dumps({k: row[k] for k in ["label", "exit_code", "timed_out", "wall_seconds"]}),
            flush=True,
        )
        if code != 0 or timeout:
            raise RuntimeError("native restoration command failed: " + label)
        return log_paths

    try:
        logs = run(
            "BUILD_EXPORTERS",
            [
                "cargo",
                "test",
                "--profile",
                "measurement",
                "--locked",
                "-p",
                "rodas5p-core",
                "--test",
                "laguerre_component_export",
                "--test",
                "laguerre_adjoint_holdout",
                "--no-run",
                "--message-format=json",
            ],
            600,
        )
        binaries: dict[str, Path] = {}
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
        result["exporter_binaries"] = {
            k: {"path": str(v), "sha256": digest(v), "bytes": v.stat().st_size}
            for k, v in binaries.items()
        }

        for name, selector in [
            ("laguerre_component_export", "export_components"),
            ("laguerre_adjoint_holdout", "plan_only"),
        ]:
            run(
                "RUN_" + selector,
                [
                    str(binaries[name]),
                    "--ignored",
                    "--exact",
                    selector,
                    "--nocapture",
                    "--test-threads=1",
                ],
                60,
            )

        run(
            "DENSE_CACHE_REGRESSIONS",
            [
                "cargo",
                "test",
                "--profile",
                "measurement",
                "--locked",
                "-p",
                "vigilode",
                "--lib",
                "dense_cache_regressions",
                "--",
                "--nocapture",
                "--test-threads=1",
            ],
            600,
        )

        smoke_logs = run(
            "RUN_PHASE_PROBE_SMOKE",
            [
                "cargo",
                "run",
                "--profile",
                "measurement",
                "--locked",
                "-p",
                "vigilode",
                "--example",
                "frg_dense_cache_phase_probe",
                "--",
                "--mode",
                "smoke",
            ],
            600,
        )
        smoke_stdout = smoke_logs["stdout.log"].read_text()
        smoke_payload = None
        for line in smoke_stdout.splitlines():
            if line.startswith("PHASE_PROBE_SMOKE_OK "):
                smoke_payload = json.loads(line[len("PHASE_PROBE_SMOKE_OK ") :])
                break
        assert smoke_payload is not None, "missing PHASE_PROBE_SMOKE_OK marker"
        manifest_dir_path = Path(smoke_payload["manifest_dir"]).resolve()
        assert manifest_dir_path.is_relative_to(root), (
            f"compiled binary manifest_dir {manifest_dir_path} does not point inside restored tree {root}"
        )
        result["phase_probe_smoke_manifest_dir"] = str(manifest_dir_path)
        result["manifest_dir_verified_inside_restored_tree"] = True

        run(
            "MOL_V2_R2_CONTRACTS",
            [
                "cargo",
                "test",
                "--profile",
                "measurement",
                "--locked",
                "-p",
                "rodas5p-integrators",
                "--test",
                "mol_v2_r2_contracts",
                "--",
                "--test-threads=1",
            ],
            600,
        )

        run(
            "EPOCH_V2_SOURCE_BASELINE_CONTRACTS",
            [
                "cargo",
                "test",
                "--profile",
                "measurement",
                "--locked",
                "-p",
                "rodas5p-integrators",
                "--test",
                "epoch_v2_source_baseline_contracts",
                "--",
                "--test-threads=1",
            ],
            300,
        )

        result["payload_changes_after_execution"] = changed_inputs()
        result["unexpected_created_files_after_execution"] = unexpected_created_files()
        assert not result["payload_changes_after_execution"]
        assert not result["unexpected_created_files_after_execution"]
        result["status"] = "PASS_BOUNDED_RESTORED_CONSUMERS"
    except Exception as error:
        result["status"] = "FAILED_OR_INCOMPLETE"
        result["failure"] = repr(error)
        result["payload_changes_after_execution"] = changed_inputs()
    finally:
        if not args.keep_target and args.target.exists():
            shutil.rmtree(args.target, ignore_errors=True)
            result["disposable_target_cleaned_after_receipt"] = True
        result["finished_utc"] = datetime.datetime.now(datetime.timezone.utc).isoformat()
        save()

    print(json.dumps({"status": result["status"], "receipt": str(result_path.resolve())}), flush=True)
    if result["status"] != "PASS_BOUNDED_RESTORED_CONSUMERS":
        raise SystemExit(1)


if __name__ == "__main__":
    main()
