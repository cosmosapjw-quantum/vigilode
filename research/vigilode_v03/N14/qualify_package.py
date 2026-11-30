#!/usr/bin/env python3
"""Exactly two archive builds and three targeted integrity fixtures for N14."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import signal
import subprocess
import sys
import tarfile
import time

BASE = "461e71d18e6d2e0a51d9bba13219b5857b4ff6a4"
ID = "vigilode-frg-research-20261130-n14"
def need(ok, msg):
    if not ok:
        raise ValueError(msg)
def sha(p):
    with Path(p).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()
def put(path, data):
    path.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")
def safe_extract(archive, parent, expected):
    need(not parent.exists(), "extraction directory must be absent")
    need(sha(archive) == expected, "outer archive hash mismatch")
    parent.mkdir()
    seen = set()
    total = 0
    with tarfile.open(archive, "r:gz") as t:
        for m in t:
            p = PurePosixPath(m.name)
            need(not p.is_absolute() and ".." not in p.parts and
                 p.parts[0] == ID and p.as_posix() == m.name and
                 "\\" not in m.name and len(p.parts) > 1, "unsafe archive member")
            need(m.isfile() and m.name not in seen, "nonregular or duplicate archive member")
            need(0 <= m.size <= 100 * 1024 * 1024, "member size bound")
            seen.add(m.name)
            total += m.size
            need(len(seen) <= 20000 and total <= 512 * 1024 * 1024, "archive finite extraction bound")
            dest = parent.joinpath(*p.parts)
            dest.parent.mkdir(parents=True, exist_ok=True)
            with t.extractfile(m) as f, dest.open("xb") as g:
                shutil.copyfileobj(f, g)
            need(dest.stat().st_size == m.size, "truncated extracted file")
    return parent / ID, {"files": len(seen), "uncompressed_bytes": total, "safe_unique_regular_members": True}
def main():
    p = argparse.ArgumentParser()
    p.add_argument("--repo", type=Path, required=True)
    p.add_argument("--preserved", type=Path, required=True)
    p.add_argument("--vendor", type=Path, required=True)
    p.add_argument("--overlay", type=Path, required=True)
    a = p.parse_args()
    repo, preserved, vendor, overlay = [x.resolve() for x in (a.repo, a.preserved, a.vendor, a.overlay)]
    n = repo / "research/vigilode_v03/N14"
    out = n / "package_run"
    need(not out.exists(), "preserve prior package evidence")
    need(preserved.is_dir(), "precreated preserved directory required")
    out.mkdir()
    env = os.environ.copy()
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    records = []
    def run(label, argv):
        so, se = out / (label + ".stdout"), out / (label + ".stderr")
        t0 = time.monotonic()
        with so.open("xb") as f, se.open("xb") as e:
            proc = subprocess.Popen(list(map(str, argv)), cwd=repo, env=env,
                                    stdout=f, stderr=e, start_new_session=True)
            try:
                code = proc.wait(timeout=180)
            except subprocess.TimeoutExpired:
                try:
                    os.killpg(proc.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                proc.wait(timeout=30)
                code = 124
        rec = {"label": label, "argv": list(map(str, argv)), "exit_code": code,
               "elapsed_seconds": time.monotonic() - t0,
               "stdout": {"path": str(so.relative_to(n)), "sha256": sha(so)},
               "stderr": {"path": str(se.relative_to(n)), "sha256": sha(se)}}
        records.append(rec)
        put(out / "COMMANDS.json", records)
        print(json.dumps({"label": label, "exit_code": code, "seconds": rec["elapsed_seconds"]}), flush=True)
        return code, so.read_text(), se.read_text()
    outputs = [preserved / (ID + ".tar.gz"), preserved / "reproduction.tar.gz"]
    builds = []
    for i, output in enumerate(outputs, 1):
        rc, stdout, stderr = run("archive_" + str(i), [
            sys.executable, n / "package_candidate.py", "--repo", repo, "--source-commit", BASE,
            "--vendor", vendor, "--overlay", overlay, "--output", output])
        need(rc == 0, "archive builder failure")
        builds.append(json.loads(stdout))
    need(builds[0]["archive_sha256"] == builds[1]["archive_sha256"], "archive hashes differ")
    need(outputs[0].read_bytes() == outputs[1].read_bytes(), "archive bytes differ")
    need(builds[0]["manifest_sha256"] == builds[1]["manifest_sha256"], "manifest hashes differ")
    root, extraction = safe_extract(outputs[0], preserved / "extract", builds[0]["archive_sha256"])
    expected = builds[0]["manifest_sha256"]
    verify_argv = [sys.executable, root / "verify_candidate.py", root, "--expected-manifest-sha256", expected]
    rc, stdout, stderr = run("verify_original", verify_argv)
    need(rc == 0, "positive integrity failed")
    positive = json.loads(stdout)
    manifest = json.loads((root / "ENVELOPE_MANIFEST.json").read_text())
    shutil.copyfile(root / "ENVELOPE_MANIFEST.json", n / "ENVELOPE_MANIFEST.json")
    need(sha(n / "ENVELOPE_MANIFEST.json") == expected, "manifest serialization identity mismatch")
    vendor_toml = next(x for x in sorted(manifest["files"]) if x.startswith("vendor/") and x.endswith("/Cargo.toml"))
    fixtures = [
        ("missing_review", "RELEASE_REVIEW.md", "delete", "missing mandatory"),
        ("manifest_mutation", "ENVELOPE_MANIFEST.json", "append", "manifest SHA256 mismatch"),
        ("vendor_payload_mutation", vendor_toml, "flip", "file SHA256 mismatch"),
    ]
    negatives = []
    for label, rel, action, diagnostic in fixtures:
        path = root / rel
        original = path.read_bytes()
        try:
            if action == "delete":
                path.unlink()
            elif action == "append":
                path.write_bytes(original + b"\n")
            else:
                need(bool(original), "empty payload fixture")
                changed = bytearray(original)
                changed[0] ^= 1
                path.write_bytes(changed)
            rc, stdout, stderr = run(label, verify_argv)
            rec = {"case": label, "path": rel, "action": action, "exit_code": rc,
                   "rejected": rc != 0 and diagnostic in stderr,
                   "expected_diagnostic": diagnostic, "actual_diagnostic": stderr.strip(),
                   "original_sha256": hashlib.sha256(original).hexdigest(),
                   "mutated_sha256": sha(path) if path.exists() else None}
            negatives.append(rec)
        finally:
            path.write_bytes(original)
        need(sha(path) == hashlib.sha256(original).hexdigest(), "fixture restoration failure")
        need(negatives[-1]["rejected"], "integrity fixture not rejected for intended reason")
    rc, stdout, stderr = run("verify_restored", verify_argv)
    need(rc == 0, "restored envelope failed")
    integrity = {"node": "V03-N14", "status": "PASS_SCOPED_INTEGRITY",
                 "positive": positive, "negative_fixtures": negatives,
                 "negative_count": len(negatives), "rejected_count": sum(v["rejected"] for v in negatives),
                 "restored_verification": json.loads(stdout),
                 "outer_archive_sha256": builds[0]["archive_sha256"],
                 "expected_manifest_sha256": expected,
                 "scope": "targeted missing-review, manifest and vendor payload mutations only"}
    put(n / "INTEGRITY_RESULTS.json", integrity)
    result = {"node": "V03-N14", "candidate_id": ID,
              "envelope_version": builds[0]["envelope_version"], "cargo_workspace_version": "0.2.0",
              "source_commit": BASE, "source_tree": builds[0]["source_tree"],
              "source_files": builds[0]["source_file_count"],
              "envelope_files": builds[0]["envelope_file_count"],
              "archive_name": outputs[0].name,
              "archive_sha256": builds[0]["archive_sha256"],
              "archive_bytes": builds[0]["archive_bytes"],
              "envelope_manifest_sha256": expected, "archive_builds": builds,
              "byte_identical": True, "extraction": extraction,
              "extracted_root": str(root), "vendor_packages": builds[0]["vendor_package_count"],
              "vendor_payload_files": builds[0]["vendor_payload_file_count"],
              "mandatory_integrity": "PASS_SCOPED_INTEGRITY",
              "offline_execution": "PENDING; see OFFLINE_AND_REPRODUCTION_RESULTS.json",
              "publication_state": "UNPUBLISHED_RESEARCH_CANDIDATE",
              "scientific_release_ready": False, "solver_release": "NO_SOLVER_RELEASE",
              "G0": "NOT_REQUALIFIED", "production": "HOLD",
              "archive_authority": "exact archive and manifest digests published with research branch receipt; not signed attestation"}
    put(n / "RELEASE_MANIFEST.json", result)
    print(json.dumps(result, indent=2, sort_keys=True))
if __name__ == "__main__":
    main()
