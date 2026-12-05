#!/usr/bin/env python3
"""Create/verify a pinned whole-workspace source candidate, without publishing.

The archive contains all tracked crates, tools and fixtures, current release
evidence, source-pinned authority inputs, and literal Rust include/module-path dependencies.
Historical campaign bulk stays at the pinned repository commit. Dependencies
and the Rust toolchain are not bundled. The external receipt is the trust root.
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
import tarfile
from pathlib import Path, PurePosixPath

SCHEMA = "vigilode.source-candidate.v1"
PREFIX = "vigilode-0.3.0-exp.2-source"
RELEASE = "research/vigilode_release/20261205/"
PREFIXES = ("crates/", "tools/", "fixtures/", ".cargo/", ".github/", "docs/preview/", RELEASE)
EXACT = ("Cargo.toml", "Cargo.lock", "rust-toolchain.toml", "LICENSE", "README.md",
         "AGENTS.md", "RELEASE_SSOT.json", "RELEASE_SSOT.md", "EVOLUTION_SSOT.json",
         "EVOLUTION_SSOT.md", "RDI_SSOT.json", "RDI_SSOT.md",
         "research/vigilode_rdi/H0/REFERENCES.json", "research/vigilode_rdi/H2/REFERENCES.json")
LITERAL = re.compile(r'include(?:_str|_bytes)?!\s*\(\s*"([^"\n]+)"\s*,?\s*\)')
PATH_ATTRIBUTE = re.compile(r'#[\s]*\[\s*path\s*=\s*"([^"\n]+)"\s*\]')


def need(condition, message):
    if not condition:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def file_digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def encode(value):
    return (json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n").encode()


def safe(path):
    p = PurePosixPath(path)
    need(not p.is_absolute() and ".." not in p.parts and str(p) == path and path != ".",
         f"unsafe/noncanonical member: {path}")


def git(repo, *args):
    return subprocess.check_output(["git", "-C", str(repo), *args])


def build(repo, commit, output):
    repo = repo.resolve()
    need(re.fullmatch(r"[0-9a-f]{40}", commit), "commit must be a full Git SHA")
    need(git(repo, "rev-parse", "HEAD").decode().strip() == commit, "HEAD differs")
    need(not git(repo, "status", "--porcelain").strip(), "worktree must be clean")
    need(not output.exists() and output.parent.is_dir(), "output must be new")
    entries = {}
    for raw in git(repo, "ls-tree", "-rz", "--full-tree", commit).split(b"\0"):
        if not raw:
            continue
        identity, raw_path = raw.split(b"\t", 1)
        mode, kind, blob = identity.decode().split()
        path = raw_path.decode()
        entries[path] = {"mode": mode, "kind": kind, "git_blob": blob}
    selected = {p for p in entries if p.startswith(PREFIXES)} | set(EXACT)
    pins = json.loads((repo / "EVOLUTION_SSOT.json").read_text())["source_pins"]
    selected.update(row["path"] for row in pins)
    for wave in range(1, 7):
        for filename in ("REPORT_KO.md", "RESULT.json"):
            p = f"research/vigilode_evolution/wave{wave:02d}/{filename}"
            if p in entries:
                selected.add(p)
    need(selected <= set(entries), "selected source missing from Git commit")
    closure, checked = [], set()
    pending = [p for p in selected if p.startswith("crates/") and p.endswith(".rs")]
    while pending:
        path = pending.pop()
        if path in checked:
            continue
        checked.add(path)
        source_text = (repo / path).read_text()
        for literal in LITERAL.findall(source_text) + PATH_ATTRIBUTE.findall(source_text):
            need("\\" not in literal, f"unsupported escaped include in {path}")
            target = posixpath.normpath(posixpath.join(posixpath.dirname(path), literal))
            safe(target)
            need(target in entries, f"include missing: {path} -> {target}")
            closure.append({"from": path, "to": target})
            if target not in selected:
                selected.add(target)
                if target.endswith(".rs"):
                    pending.append(target)
    files = {}
    for path in sorted(selected):
        safe(path)
        item = entries[path]
        need(item["kind"] == "blob" and item["mode"] in ("100644", "100755"),
             f"nonregular Git source: {path}")
        q = repo / path
        need(q.is_file() and not q.is_symlink(), f"nonregular working source: {path}")
        data = q.read_bytes()
        blob = hashlib.sha1(b"blob " + str(len(data)).encode() + b"\0" + data).hexdigest()
        need(blob == item["git_blob"], f"working bytes differ from source commit: {path}")
        files[path] = {"sha256": digest(data), "bytes": len(data),
                       "git_blob": blob, "mode": item["mode"]}
    manifest = {"schema": SCHEMA, "prefix": PREFIX, "source_commit": commit,
                "source_tree": git(repo, "rev-parse", commit + "^{tree}").decode().strip(),
                "candidate_version": "0.3.0-exp.2", "publication_state": "UNPUBLISHED_CANDIDATE",
                "dependencies_bundled": False, "toolchain_bundled": False,
                "scope": "workspace source and current release evidence; historical campaign bulk at pinned Git commit",
                "literal_include_and_module_path_closure": sorted(closure, key=lambda x: (x["from"], x["to"])),
                "generated_includes": ["crates/vigilode-bench build.rs generates OUT_DIR/source_manifest.txt",
                                       "packet_trajectory.rs CARGO_MANIFEST_DIR/tests/support include is inside crates/"],
                "files": files}
    encoded = encode(manifest)
    with output.open("xb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=6) as gz:
            with tarfile.open(fileobj=gz, mode="w|", format=tarfile.PAX_FORMAT) as archive:
                for path in sorted([*files, "SOURCE_MANIFEST.json"]):
                    data = encoded if path == "SOURCE_MANIFEST.json" else (repo / path).read_bytes()
                    if path in files:
                        need(digest(data) == files[path]["sha256"], f"source changed while packing: {path}")
                    info = tarfile.TarInfo(PREFIX + "/" + path)
                    info.size = len(data)
                    info.mode = 0o755 if path in files and files[path]["mode"] == "100755" else 0o644
                    info.uid = info.gid = info.mtime = 0
                    archive.addfile(info, io.BytesIO(data))
    receipt = {"schema": SCHEMA, "archive": str(output), "archive_sha256": file_digest(output),
               "archive_bytes": output.stat().st_size, "manifest_sha256": digest(encoded),
               "source_commit": commit, "source_tree": manifest["source_tree"],
               "members": len(files) + 1, "prefix": PREFIX, "execution_verification": "pending"}
    receipt_path = output.with_name(output.name + ".receipt.json")
    with receipt_path.open("xb") as f:
        f.write(encode(receipt))
    return receipt


def verify(archive_path, receipt_path, extract):
    receipt = json.loads(receipt_path.read_text())
    need(receipt["schema"] == SCHEMA and receipt["prefix"] == PREFIX, "receipt schema/prefix")
    need(file_digest(archive_path) == receipt["archive_sha256"], "archive hash mismatch")
    if extract is not None:
        need(not extract.exists() and extract.parent.is_dir(), "extraction destination must be new")
    with tarfile.open(archive_path, "r:gz") as archive:
        members = archive.getmembers()
        names = [m.name for m in members]
        need(len(names) == len(set(names)) == receipt["members"], "duplicate/count mismatch")
        for member in members:
            safe(member.name)
            need(member.isfile() and member.name.startswith(PREFIX + "/"), "nonregular/wrong-root member")
        manifest_bytes = archive.extractfile(PREFIX + "/SOURCE_MANIFEST.json").read()
        need(digest(manifest_bytes) == receipt["manifest_sha256"], "manifest hash mismatch")
        manifest = json.loads(manifest_bytes)
        need(manifest["schema"] == SCHEMA and manifest["source_commit"] == receipt["source_commit"]
             and manifest["source_tree"] == receipt["source_tree"], "source receipt mismatch")
        expected = {PREFIX + "/" + p for p in manifest["files"]} | {PREFIX + "/SOURCE_MANIFEST.json"}
        need(set(names) == expected, "unexpected/missing members")
        for path, record in manifest["files"].items():
            safe(path)
            member = archive.getmember(PREFIX + "/" + path)
            data = archive.extractfile(member).read()
            need(len(data) == record["bytes"] and digest(data) == record["sha256"], f"payload mismatch: {path}")
            expected_mode = 0o755 if record["mode"] == "100755" else 0o644
            need(member.mode == expected_mode, f"mode mismatch: {path}")
        if extract is not None:
            extract.mkdir()
            for member in members:
                rel = member.name[len(PREFIX) + 1:]
                target = extract / rel
                target.parent.mkdir(parents=True, exist_ok=True)
                with target.open("xb") as stream:
                    stream.write(archive.extractfile(member).read())
                target.chmod(member.mode)
    return {"status": "payload_verified", "source_commit": receipt["source_commit"],
            "source_tree": receipt["source_tree"], "members": len(members),
            "archive_sha256": receipt["archive_sha256"],
            "extracted_to": str(extract) if extract else None,
            "execution_verification": "not_performed_by_this_tool"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    subs = parser.add_subparsers(dest="command", required=True)
    create = subs.add_parser("build")
    create.add_argument("--repo", type=Path, required=True)
    create.add_argument("--commit", required=True)
    create.add_argument("--output", type=Path, required=True)
    check = subs.add_parser("verify")
    check.add_argument("--archive", type=Path, required=True)
    check.add_argument("--receipt", type=Path, required=True)
    check.add_argument("--extract", type=Path)
    args = parser.parse_args()
    try:
        result = (build(args.repo, args.commit, args.output) if args.command == "build" else
                  verify(args.archive, args.receipt, args.extract))
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError, tarfile.TarError) as error:
        parser.exit(1, f"SOURCE_CANDIDATE_REJECTED: {error}\n")
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
