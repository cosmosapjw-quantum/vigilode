#!/usr/bin/env python3
"""Verify an extracted, externally authenticated N14 research envelope.

The caller must first verify the outer archive digest and extract only safe,
unique regular-file members. This verifier then requires the separately trusted
manifest digest. Integrity is not scientific qualification or publication.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import stat
import tomllib
from pathlib import Path, PurePosixPath

SCHEMA = "vigilode-r2-experimental-envelope-v1"
ENVELOPE_ID = "vigilode-0.3.0-exp.1-preview"
ENVELOPE_VERSION = "0.3.0-exp.1"
SOURCE_COMMIT = "63012de3c23fa190d3e5c3c4b1797bac2c614ee0"
SOURCE_TREE = "d78febec8afbc114ed077e8b6c8d2fb718c9d055"
MANIFEST_NAME = "ENVELOPE_MANIFEST.json"
MANDATORY_OVERLAY = (
    "RELEASE_REVIEW.md", "USER_CONTRACT.md", "SUPPORT_MATRIX.json",
    "SOURCE_IDENTITY.json", "TEST_INVENTORY.json", "REPRODUCE.md",
    "run_offline.py", "RELEASE_NOTES.md", "POLICY_CORRECTION.md",
)
FRG_TESTS = {
    "rodas5p-core": ("frg_connection", "frg_shifted_gain_transport"),
    "rodas5p-integrators": (
        "frg_adapter_examples", "frg_attempt_contract", "frg_discrete_goal",
        "frg_guard_contract", "frg_inner_budget", "frg_observation_closure",
        "frg_reconstruction_goal", "frg_stage_dual", "frg_stage_enclosure",
    ),
    "vigilode": ("frg_representation_bridge",),
}
INHERITED_TESTS = (
    "scoped_release_qualification", "release_endpoint_contracts",
    "release_mol_contracts", "low_rank_endpoint_contracts",
    "release_sparse_jvp_failure", "release_time_aware",
)
MANDATORY_SOURCE = (
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "LICENSE",
    "AGENTS.md", "SSOT.json", "SSOT.md",
    "tools/cargo-offline.sh", "tools/validate-cargo-vendor.py",
    "fixtures/rodas5p_coefficients_snapshot.json",
    "crates/vigilode/examples/scoped_endpoint_quickstart.rs",
    "crates/vigilode/examples/r2_preview_quickstart.rs",
    "crates/vigilode/tests/r2_preview_sphere_regression.rs",
    "fixtures/r2_preview/REFERENCE_IDENTITY.json",
    "research/unified_combination_referee_20261201/results/UC_C6_SPARSE_PATHS.jsonl",
    "research/vigilode_v03/EXECUTION_STATE.json",
    "research/vigilode_v03/N01/EXACT_BRIDGE_RESULTS.json",
    "research/vigilode_v03/N02/EXACT_RESULTS.json",
    "research/vigilode_v03/N03/EXACT_RESULTS.json",
    "research/vigilode_v03/N03/ACTUAL_TABLEAU.json",
    "research/vigilode_v03/N05/EXACT_RESULTS.json",
    "research/vigilode_v03/N06/EXACT_RESULTS.json",
    "research/vigilode_v03/N07/EXACT_RESULTS.json",
    "research/vigilode_v03/N08/EXACT_RESULTS.json",
)
HEX64 = re.compile(r"[0-9a-f]{64}\Z")


class IntegrityError(ValueError):
    pass


def need(condition: bool, message: str) -> None:
    if not condition:
        raise IntegrityError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, f"duplicate JSON key: {key}")
        result[key] = value
    return result


def load_json_bytes(data: bytes):
    return json.loads(data.decode("utf-8"), object_pairs_hook=unique_object)


def safe_relative(relative: str) -> PurePosixPath:
    need(isinstance(relative, str) and bool(relative), "empty/nonstring relative path")
    need("\x00" not in relative and "\\" not in relative, f"unsafe path: {relative!r}")
    p = PurePosixPath(relative)
    need(not p.is_absolute() and ".." not in p.parts, f"unsafe path: {relative!r}")
    need(p.as_posix() == relative and relative != ".", f"noncanonical path: {relative!r}")
    return p


def regular(root: Path, relative: str) -> Path:
    pp = safe_relative(relative)
    p = root
    for part in pp.parts:
        p = p / part
        need(not p.is_symlink(), f"symlink forbidden: {relative}")
    need(p.is_file() and stat.S_ISREG(p.stat().st_mode), f"missing/nonregular file: {relative}")
    need(p.resolve().is_relative_to(root.resolve()), f"external path: {relative}")
    return p


def file_digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def bytes_digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git_blob_digest(data: bytes) -> str:
    return hashlib.sha1(b"blob " + str(len(data)).encode("ascii") + b"\0" + data).hexdigest()


def inventory(root: Path) -> set[str]:
    need(root.is_dir() and not root.is_symlink(), "root must be a real directory")
    result: set[str] = set()
    for current, directories, files in os.walk(root, followlinks=False):
        base = Path(current)
        for name in directories:
            p = base / name
            need(not p.is_symlink() and stat.S_ISDIR(p.lstat().st_mode),
                 f"nonregular directory: {p.relative_to(root)}")
        for name in files:
            p = base / name
            relative = p.relative_to(root).as_posix()
            regular(root, relative)
            need(relative not in result, f"duplicate file: {relative}")
            result.add(relative)
    return result


def validate_vendor(vendor_root: Path, lock_bytes: bytes):
    """Return exact lock-bound vendor inventory, checking every payload byte."""
    need(vendor_root.is_dir() and not vendor_root.is_symlink(), "missing/nonregular vendor root")
    lock = tomllib.loads(lock_bytes.decode("utf-8"))
    locked: dict[str, str] = {}
    for package in lock["package"]:
        if "source" not in package:
            continue
        need(package["source"].startswith("registry+"),
             f"nonregistry dependency unsupported by envelope: {package['name']}")
        checksum = package.get("checksum")
        need(isinstance(checksum, str) and HEX64.fullmatch(checksum) is not None,
             f"invalid locked checksum: {package['name']}")
        key = package["name"] + "@" + package["version"]
        need(key not in locked, f"duplicate locked package: {key}")
        locked[key] = checksum
    need(bool(locked), "empty registry dependency inventory")
    seen: dict[str, str] = {}
    expected_files: set[str] = set()
    payload_files = 0
    for package_dir in sorted(vendor_root.iterdir()):
        need(package_dir.is_dir() and not package_dir.is_symlink(),
             f"unexpected vendor item: {package_dir.name}")
        prefix = package_dir.name
        safe_relative(prefix)
        metadata_path = regular(vendor_root, prefix + "/.cargo-checksum.json")
        metadata = load_json_bytes(metadata_path.read_bytes())
        pkg = tomllib.loads(regular(vendor_root, prefix + "/Cargo.toml").read_text())["package"]
        key = pkg["name"] + "@" + pkg["version"]
        need(key not in seen and key in locked, f"unexpected/duplicate vendor package: {key}")
        need(metadata.get("package") == locked[key], f"vendor package checksum mismatch: {key}")
        seen[key] = metadata["package"]
        expected_files.add(prefix + "/.cargo-checksum.json")
        files = metadata.get("files")
        need(isinstance(files, dict), f"invalid checksum file map: {key}")
        for relative, expected in files.items():
            safe_relative(relative)
            name = prefix + "/" + relative
            need(name not in expected_files, f"duplicate checksum entry: {name}")
            need(isinstance(expected, str) and HEX64.fullmatch(expected) is not None,
                 f"invalid payload checksum: {name}")
            p = regular(vendor_root, name)
            need(p.resolve().is_relative_to(package_dir.resolve()), f"external package file: {name}")
            need(file_digest(p) == expected, f"vendor payload mismatch: {name}")
            expected_files.add(name)
            payload_files += 1
    need(seen == locked, "vendor inventory does not cover Cargo.lock exactly")
    need(inventory(vendor_root) == expected_files, "unexpected/missing vendor payload files")
    return {
        "lock_sha256": bytes_digest(lock_bytes),
        "package_count": len(seen),
        "payload_file_count": payload_files,
        "checksum_metadata_file_count": len(seen),
        "package_hashes": dict(sorted(seen.items())),
    }, expected_files


def required_paths() -> set[str]:
    result = set(MANDATORY_OVERLAY) | {"verify_candidate.py", MANIFEST_NAME}
    result.update("source/" + name for name in MANDATORY_SOURCE)
    for crate, names in FRG_TESTS.items():
        result.update(f"source/crates/{crate}/tests/{name}.rs" for name in names)
    result.update(f"source/crates/vigilode/tests/{name}.rs" for name in INHERITED_TESTS)
    result.update(f"source/research/vigilode_v03/N{i:02d}/NODE_CLOSEOUT.json" for i in range(1, 14))
    return result


def verify(root: Path, expected_manifest_sha256: str):
    need(isinstance(expected_manifest_sha256, str) and
         HEX64.fullmatch(expected_manifest_sha256) is not None,
         "externally supplied manifest SHA256 must be 64 lowercase hex characters")
    need(root.is_dir() and not root.is_symlink(), "root must be an extracted real directory")
    root = root.resolve()
    manifest_path = regular(root, MANIFEST_NAME)
    manifest_bytes = manifest_path.read_bytes()
    need(bytes_digest(manifest_bytes) == expected_manifest_sha256, "manifest SHA256 mismatch")
    manifest = load_json_bytes(manifest_bytes)
    for key, expected in (
        ("schema", SCHEMA), ("envelope_id", ENVELOPE_ID),
        ("envelope_version", ENVELOPE_VERSION), ("crate_version", "0.3.0-exp.1"),
        ("source_commit", SOURCE_COMMIT), ("source_tree", SOURCE_TREE),
        ("publication_state", "UNPUBLISHED_EXPERIMENTAL_CANDIDATE"),
        ("toolchain_bundled", False),
    ):
        need(manifest.get(key) == expected, f"unexpected manifest field: {key}")
    files = manifest.get("files")
    need(isinstance(files, dict) and MANIFEST_NAME not in files, "invalid manifest file inventory")
    actual = inventory(root)
    need(required_paths() <= actual, "missing mandatory review, contract, source, fixture or test")
    need(actual == set(files) | {MANIFEST_NAME}, "unexpected/missing envelope files")
    specs = load_json_bytes(regular(root, "TEST_INVENTORY.json").read_bytes())["binaries"]
    need(len(specs) == 31, "test inventory count")
    for spec in specs:
        p = regular(root, "source/" + spec["source"])
        need(file_digest(p) == spec["source_sha256"], "test source hash mismatch")
    source_count = 0
    for relative, metadata in files.items():
        need(isinstance(metadata, dict), f"invalid file metadata: {relative}")
        p = regular(root, relative)
        data = p.read_bytes()
        need(type(metadata.get("bytes")) is int and metadata["bytes"] == len(data),
             f"file size mismatch: {relative}")
        need(bytes_digest(data) == metadata.get("sha256"), f"file SHA256 mismatch: {relative}")
        if relative.startswith("source/"):
            source_count += 1
            need(metadata.get("kind") == "source", f"untyped source: {relative}")
            need(metadata.get("git_mode") in ("100644", "100755"), f"invalid Git mode: {relative}")
            need(metadata.get("source_path") == relative.removeprefix("source/"),
                 f"source path mismatch: {relative}")
            need(git_blob_digest(data) == metadata.get("git_blob"),
                 f"source Git blob identity mismatch: {relative}")
    need(manifest.get("source_file_count") == source_count, "source file count mismatch")
    source_identity = load_json_bytes(regular(root, "SOURCE_IDENTITY.json").read_bytes())
    need(source_identity.get("source_commit") == SOURCE_COMMIT and
         source_identity.get("source_tree") == SOURCE_TREE, "overlay source identity mismatch")
    cargo = tomllib.loads(regular(root, "source/Cargo.toml").read_text())
    need(cargo["workspace"]["package"]["version"] == "0.3.0-exp.1", "crate version drift")
    toolchain = tomllib.loads(regular(root, "source/rust-toolchain.toml").read_text())
    need(toolchain["toolchain"]["channel"] == "1.94.1", "toolchain drift")
    vendor, vendor_files = validate_vendor(
        root / "vendor", regular(root, "source/Cargo.lock").read_bytes())
    need(manifest.get("vendor") == vendor, "vendor summary mismatch")
    need({"vendor/" + p for p in vendor_files} ==
         {p for p in files if p.startswith("vendor/")}, "vendor manifest coverage mismatch")
    return {
        "status": "INTEGRITY_VERIFIED",
        "scope": "Byte identity, mandatory documents and dependencies; not scientific qualification",
        "envelope_id": ENVELOPE_ID,
        "manifest_sha256": expected_manifest_sha256,
        "source_commit": SOURCE_COMMIT,
        "source_tree": SOURCE_TREE,
        "source_file_count": source_count,
        "envelope_file_count": len(actual),
        "vendor_package_count": vendor["package_count"],
        "vendor_payload_file_count": vendor["payload_file_count"],
        "publication_state": manifest["publication_state"],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--expected-manifest-sha256", required=True)
    args = parser.parse_args()
    try:
        result = verify(args.root, args.expected_manifest_sha256)
    except (IntegrityError, OSError, KeyError, TypeError, ValueError) as exc:
        parser.exit(1, f"INTEGRITY_REJECTED: {exc}\n")
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

