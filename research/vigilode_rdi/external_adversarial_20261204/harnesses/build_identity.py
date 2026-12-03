"""Bind a clean build's artifacts to preserved and current compilation inputs.

The caller should add every returned ``verified_paths`` entry to its before/after
run snapshot and compare the before snapshot with these expected hashes. HEAD may
advance when evidence is committed; exact consumed bytes are the binding here.
"""
from __future__ import annotations

import hashlib
import json
import pathlib
import re
from typing import Any


def verify_build_identity(build_dir: pathlib.Path, repo_root: pathlib.Path) -> dict[str, Any]:
    build_dir, repo_root = build_dir.resolve(), repo_root.resolve()
    receipt_path = build_dir / "BUILD_RECEIPT.json"
    receipt_bytes = receipt_path.read_bytes()
    receipt_sha = hashlib.sha256(receipt_bytes).hexdigest()
    receipt = json.loads(receipt_bytes)
    if (receipt.get("schema") != "RDI-external-clean-build-v1"
            or receipt.get("status") != "PASS_CLEAN_BUILD_AND_FIXTURE_CALLBACK_VERIFICATION"
            or receipt.get("inputs_unchanged") is not True
            or receipt.get("old_tmp_binaries_consumed") is not False):
        raise ValueError("build receipt does not attest a successful clean build")
    before, after = receipt.get("inputs_before"), receipt.get("inputs_after")
    if not isinstance(before, dict) or not before or before != after:
        raise ValueError("build receipt input snapshots are absent or disagree")
    recorded_repo = pathlib.Path(receipt["repository"])
    recorded_build = pathlib.Path(receipt["build_dir"])
    if not recorded_repo.is_absolute() or not recorded_build.is_absolute():
        raise ValueError("build receipt roots must be absolute")
    prefix = pathlib.Path("research/vigilode_rdi/external_adversarial_20261204")
    required = {prefix / "harnesses" / name for name in (
        "rdi_c_sundials_bench.c", "rdi_fortran_bench.f90", "rdi_fortran_cases.f90",
        "rdi_fortran_bridge.c", "malloc_counter_preload.c", "pirock_guard.c")}
    required.add(prefix / "repro/build_clean.py")
    observed_repo_inputs: set[pathlib.Path] = set()
    verified: dict[str, str] = {}

    def observe(path: pathlib.Path, expected: str, label: str) -> None:
        if not isinstance(expected, str) or re.fullmatch(r"[0-9a-f]{64}", expected) is None:
            raise ValueError(label + ": malformed expected SHA-256")
        digest = hashlib.sha256()
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1 << 20), b""):
                digest.update(chunk)
        if digest.hexdigest() != expected:
            raise ValueError(label + ": bytes do not match the clean build")
        key = str(path.resolve())
        if key in verified and verified[key] != expected:
            raise ValueError(label + ": conflicting file identities")
        verified[key] = expected

    for stored, expected in before.items():
        original = pathlib.Path(stored)
        if not original.is_absolute() or ".." in original.parts:
            raise ValueError("malformed build input path")
        if original.is_relative_to(recorded_repo):
            relative = original.relative_to(recorded_repo)
            observed_repo_inputs.add(relative)
            current = repo_root / relative
            snapshot = build_dir / "source_snapshot" / relative
        else:
            current = original
            snapshot = build_dir / "source_snapshot/external" / original.relative_to("/")
        observe(snapshot, expected, "preserved source snapshot " + stored)
        observe(current, expected, "current build input " + stored)
    if not required.issubset(observed_repo_inputs):
        missing = sorted(str(p) for p in required - observed_repo_inputs)
        raise ValueError("receipt omits required adapter/build inputs: " + ", ".join(missing))

    artifacts = receipt.get("artifacts")
    expected_artifacts = {"rdi_c_sundials_bench", "rdi_fortran_bench", "libmalloc_counter.so"}
    if not isinstance(artifacts, dict) or not expected_artifacts.issubset(artifacts):
        raise ValueError("receipt omits compiled adapter/allocation artifacts")
    binary_hashes: dict[str, str] = {}
    for name, artifact in artifacts.items():
        if pathlib.Path(name).name != name or name in ("", ".", ".."):
            raise ValueError("invalid artifact name")
        if pathlib.Path(artifact["path"]) != recorded_build / name:
            raise ValueError("artifact metadata belongs to a different build path")
        binary = build_dir / name
        observe(binary, artifact["sha256"], "compiled artifact " + name)
        if binary.stat().st_size != artifact.get("bytes"):
            raise ValueError("compiled artifact size does not match receipt: " + name)
        binary_hashes[name] = artifact["sha256"]
        dependencies = artifact.get("shared_dependencies")
        if not isinstance(dependencies, dict) or not dependencies:
            raise ValueError("compiled artifact lacks shared-dependency identities: " + name)
        for library, identity in dependencies.items():
            observe(pathlib.Path(library), identity["sha256"], "recorded shared dependency " + library)

    observe(receipt_path, receipt_sha, "build receipt changed during verification")
    return {
        "status": "verified_build_identity",
        "build_receipt": str(receipt_path),
        "build_receipt_sha256": receipt_sha,
        "build_git_head": receipt.get("git_head"),
        "current_repository": str(repo_root),
        "consumed_inputs_verified": len(before),
        "source_snapshot_inputs_verified": len(before),
        "artifact_sha256": binary_hashes,
        "verified_paths": verified,
        "scope": "compiled artifact, current and snapshotted input bytes, and recorded shared-library bytes; not a new compiler run",
    }
