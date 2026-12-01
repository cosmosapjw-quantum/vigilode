#!/usr/bin/env python3
"""Build one deterministic, unpublished N14 research envelope from exact inputs.

No downloads, compilation, Git mutation or solver publication occur. Run twice
with identical source/overlay/vendor inputs and different absent output paths.
The returned archive and manifest SHA256 values must be carried outside the
envelope as trusted identities. The source snapshot deliberately predates N14.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import io
import json
import posixpath
import re
import subprocess
import sys
import tarfile
from pathlib import Path

sys.dont_write_bytecode = True
import verify_candidate as verifier

OLD_SOURCE_MANIFEST = "docs/vigilode_vr6b_final_scoped_review_20261129/PACKAGE_MANIFEST.json"
HISTORICAL_PREFIXES = (
    "docs/vigilode_vr6a_scoped_release_20261129/",
    "docs/vigilode_vr6b_final_scoped_review_20261129/",
    "docs/vigilode_vr6c_scoped_delivery_20261129/",
)
SOURCE_PREFIXES = (
    "crates/", "fixtures/", "docs/preview/",
    "docs/ssot/vigilode-v0.3-frg-20261130/",
) + HISTORICAL_PREFIXES + tuple(f"research/vigilode_v03/N{i:02d}/" for i in range(1, 14))
SOURCE_EXACT = {
    "Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "LICENSE",
    "AGENTS.md", "SSOT.json", "SSOT.md", ".cargo/config.toml",
    "tools/cargo-offline.sh", "tools/validate-cargo-vendor.py",
    "research/vigilode_v03/EXECUTION_STATE.json",
    "research/unified_combination_referee_20261201/results/UC_C6_SPARSE_PATHS.jsonl",
}
LITERAL_INCLUDE = re.compile(r'include_(?:str|bytes)!\s*\(\s*"([^"\n]+)"\s*,?\s*\)')


def git(repo: Path, *args: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(repo), *args])


def encode_json(value) -> bytes:
    return (json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n").encode("utf-8")


def source_inventory(repo: Path, commit: str):
    resolved = git(repo, "rev-parse", commit + "^{commit}").decode().strip()
    verifier.need(commit == resolved == verifier.SOURCE_COMMIT, "source must be the frozen preview commit")
    tree = git(repo, "rev-parse", commit + "^{tree}").decode().strip()
    verifier.need(tree == verifier.SOURCE_TREE, "frozen source tree mismatch")
    entries = {}
    for entry in git(repo, "ls-tree", "-rz", "--full-tree", commit).split(b"\0"):
        if not entry:
            continue
        identity, raw_path = entry.split(b"\t", 1)
        mode, kind, blob = identity.decode("ascii").split()
        relative = raw_path.decode("utf-8")
        verifier.safe_relative(relative)
        verifier.need(relative not in entries, f"duplicate Git tree path: {relative}")
        entries[relative] = {"git_mode": mode, "git_kind": kind, "git_blob": blob}
    old = verifier.load_json_bytes(git(repo, "show", commit + ":" + OLD_SOURCE_MANIFEST))
    selected = set(old["members"]) | SOURCE_EXACT
    selected.update(p for p in entries if p.startswith(SOURCE_PREFIXES))
    verifier.need(selected <= set(entries), "requested source file absent from frozen Git tree")
    closure = []
    # Research records contain relocated .rs snapshots; only actual crate inputs
    # retain their compile-time relative-path meaning. Preserve snapshots as data.
    pending = sorted(p for p in selected if p.startswith("crates/") and p.endswith(".rs"))
    scanned = set()
    while pending:
        relative = pending.pop()
        if relative in scanned:
            continue
        scanned.add(relative)
        metadata = entries[relative]
        verifier.need(metadata["git_kind"] == "blob" and
                      metadata["git_mode"] in ("100644", "100755"), f"nonregular source: {relative}")
        data = verifier.regular(repo, relative).read_bytes()
        verifier.need(verifier.git_blob_digest(data) == metadata["git_blob"],
                      f"working file differs from frozen Git object: {relative}")
        for included in LITERAL_INCLUDE.findall(data.decode("utf-8")):
            # Current literal input paths contain no Rust escape sequences.
            verifier.need("\\" not in included, f"unsupported escaped include path: {relative}")
            target = posixpath.normpath(posixpath.join(posixpath.dirname(relative), included))
            verifier.safe_relative(target)
            verifier.need(target in entries, f"literal include absent from source tree: {relative}: {target}")
            closure.append({"from": relative, "literal": included, "source_path": target})
            if target not in selected:
                selected.add(target)
                if target.startswith("crates/") and target.endswith(".rs"):
                    pending.append(target)
    return resolved, tree, entries, sorted(selected), sorted(
        closure, key=lambda row: (row["from"], row["source_path"], row["literal"]))


def build(repo: Path, source_commit: str, vendor: Path, overlay: Path, output: Path):
    verifier.need(repo.is_dir() and not repo.is_symlink(), "repo must be a real worktree directory")
    verifier.need(overlay.is_dir() and not overlay.is_symlink(), "overlay must be a real directory")
    verifier.need(vendor.is_dir() and not vendor.is_symlink(), "vendor must be a real directory")
    verifier.need(not output.exists() and not output.is_symlink(), "output path already exists")
    verifier.need(output.parent.is_dir(), "output parent must already exist")
    repo, vendor, overlay = repo.resolve(), vendor.resolve(), overlay.resolve()
    output = output.parent.resolve() / output.name
    commit, tree, tree_entries, selected, include_closure = source_inventory(repo, source_commit)
    items: dict[str, Path] = {}
    files = {}
    for relative in selected:
        metadata = tree_entries[relative]
        verifier.need(metadata["git_kind"] == "blob" and
                      metadata["git_mode"] in ("100644", "100755"), f"nonregular Git source: {relative}")
        p = verifier.regular(repo, relative)
        data = p.read_bytes()
        verifier.need(verifier.git_blob_digest(data) == metadata["git_blob"],
                      f"working file differs from frozen Git object: {relative}")
        name = "source/" + relative
        items[name] = p
        files[name] = {
            "kind": "source", "source_path": relative,
            "git_blob": metadata["git_blob"], "git_mode": metadata["git_mode"],
            "bytes": len(data), "sha256": verifier.bytes_digest(data),
        }
    overlay_names = verifier.inventory(overlay)
    verifier.need(set(verifier.MANDATORY_OVERLAY) <= overlay_names, "mandatory overlay file missing")
    verifier.need(all("/" not in p for p in overlay_names), "overlay files must be at envelope root")
    verifier.need(not ({verifier.MANIFEST_NAME, "verify_candidate.py", "source", "vendor"} &
                       overlay_names), "overlay attempts to override a reserved path")
    identity = verifier.load_json_bytes(verifier.regular(overlay, "SOURCE_IDENTITY.json").read_bytes())
    verifier.need(identity.get("source_commit") == commit and identity.get("source_tree") == tree,
                  "overlay source identity mismatch")
    for relative in sorted(overlay_names):
        p = verifier.regular(overlay, relative)
        data = p.read_bytes()
        items[relative] = p
        files[relative] = {"kind": "overlay", "bytes": len(data), "sha256": verifier.bytes_digest(data)}
    verify_path = Path(__file__).resolve().with_name("verify_candidate.py")
    verifier.need(verify_path.is_file() and not verify_path.is_symlink(), "standalone verifier missing")
    data = verify_path.read_bytes()
    items["verify_candidate.py"] = verify_path
    files["verify_candidate.py"] = {"kind": "verifier", "bytes": len(data), "sha256": verifier.bytes_digest(data)}
    vendor_summary, vendor_files = verifier.validate_vendor(
        vendor, verifier.regular(repo, "Cargo.lock").read_bytes())
    for relative in sorted(vendor_files):
        p = verifier.regular(vendor, relative)
        data = p.read_bytes()
        name = "vendor/" + relative
        items[name] = p
        files[name] = {"kind": "vendor", "bytes": len(data), "sha256": verifier.bytes_digest(data)}
    verifier.need(verifier.required_paths() - {verifier.MANIFEST_NAME} <= set(items),
                  "required envelope files omitted")
    manifest = {
        "schema": verifier.SCHEMA,
        "envelope_id": verifier.ENVELOPE_ID,
        "envelope_version": verifier.ENVELOPE_VERSION,
        "crate_version": "0.3.0-exp.1",
        "source_commit": commit,
        "source_tree": tree,
        "publication_state": "UNPUBLISHED_EXPERIMENTAL_CANDIDATE",
        "toolchain_bundled": False,
        "source_file_count": len(selected),
        "source_selection": {
            "base_inventory": OLD_SOURCE_MANIFEST,
            "exact_paths": sorted(SOURCE_EXACT),
            "prefixes": list(SOURCE_PREFIXES),
            "literal_include_closure": include_closure,
            "semantics": "Explicit source subset; Git blob identity checked against current bytes before and during packing. Inclusion is not test qualification.",
        },
        "vendor": vendor_summary,
        "files": dict(sorted(files.items())),
    }
    manifest_bytes = encode_json(manifest)
    names = sorted(set(items) | {verifier.MANIFEST_NAME})
    with output.open("xb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=6) as gz:
            with tarfile.open(fileobj=gz, mode="w|", format=tarfile.PAX_FORMAT) as archive:
                for name in names:
                    if name == verifier.MANIFEST_NAME:
                        data = manifest_bytes
                    else:
                        data = items[name].read_bytes()
                        verifier.need(len(data) == files[name]["bytes"] and
                                      verifier.bytes_digest(data) == files[name]["sha256"],
                                      f"input changed while packing: {name}")
                    member = tarfile.TarInfo(verifier.ENVELOPE_ID + "/" + name)
                    member.size = len(data)
                    member.mode = 0o644
                    member.uid = member.gid = member.mtime = 0
                    member.uname = member.gname = ""
                    archive.addfile(member, io.BytesIO(data))
    return {
        "status": "CANDIDATE_ARCHIVE_CREATED_NOT_EXECUTION_VERIFIED",
        "archive": str(output),
        "archive_bytes": output.stat().st_size,
        "archive_sha256": verifier.file_digest(output),
        "manifest_sha256": verifier.bytes_digest(manifest_bytes),
        "envelope_id": verifier.ENVELOPE_ID,
        "envelope_version": verifier.ENVELOPE_VERSION,
        "source_commit": commit,
        "source_tree": tree,
        "source_file_count": len(selected),
        "envelope_file_count": len(names),
        "vendor_package_count": vendor_summary["package_count"],
        "vendor_payload_file_count": vendor_summary["payload_file_count"],
        "publication_state": manifest["publication_state"],
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--vendor", required=True, type=Path)
    parser.add_argument("--overlay", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    try:
        result = build(args.repo, args.source_commit, args.vendor, args.overlay, args.output)
    except (verifier.IntegrityError, OSError, KeyError, TypeError, ValueError,
            subprocess.CalledProcessError) as exc:
        parser.exit(1, f"PACKAGING_REJECTED: {exc}\n")
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

