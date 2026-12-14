#!/usr/bin/env python3
"""Atomic single-writer recorder for the external continuation side ledger.

Strictly uses advisor.py --form and --preview (read-only) before atomically creating
f"{side_count-1:05d}.json" with O_CREAT|O_EXCL + fsync and re-verifying via advisor.py.
Requires distinct actor and independent reviewer strings.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_trust_pins(trust_file: Path | None) -> list[str]:
    if not trust_file or not trust_file.exists():
        return []
    return [line.strip() for line in trust_file.read_text(encoding="utf-8").splitlines() if line.strip()]


def write_blob_atomic(side_dir: Path, data: bytes) -> str:
    h = sha256_bytes(data)
    blob = side_dir / f"{h}.blob"
    if blob.exists():
        if sha256_bytes(blob.read_bytes()) != h:
            raise ValueError(f"corrupted existing blob {blob}")
        return h
    tmp = side_dir / f".{h}.blob.tmp.{os.getpid()}"
    with open(tmp, "wb") as fh:
        fh.write(data)
        fh.flush()
        os.fsync(fh.fileno())
    os.replace(tmp, blob)
    return h


def write_exclusive_fsync(path: Path, data: bytes) -> None:
    fd = os.open(str(path), os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o644)
    try:
        with os.fdopen(fd, "wb") as fh:
            fh.write(data)
            fh.flush()
            os.fsync(fh.fileno())
    except BaseException:
        try:
            path.unlink()
        except OSError:
            pass
        raise


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--wt", type=Path, required=True)
    ap.add_argument("--base-ledger", type=Path, required=True)
    ap.add_argument("--base-head-file", type=Path, required=True)
    ap.add_argument("--side-ledger", type=Path, required=True)
    ap.add_argument("--side-head-file", type=Path, required=True)
    ap.add_argument("--trust-file", type=Path, required=True)
    ap.add_argument("--node", required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--actor", default="antigravity-continuation-dev-v1")
    ap.add_argument("--reviewer", required=True)
    ap.add_argument("--decision", default="PASS", choices=["PASS", "REPAIR", "REOPEN", "HALT"])
    ap.add_argument("--severity", default="NONE", choices=["NONE", "MINOR", "MAJOR", "BLOCKER"])
    ap.add_argument("--artifact-file", type=Path, required=True)
    ap.add_argument("--review-file", type=Path, required=True)
    ap.add_argument("--raw-manifest-file", type=Path, required=True)
    ap.add_argument("--validation-file", type=Path, required=True)
    args = ap.parse_args()

    if args.actor.strip() == args.reviewer.strip():
        raise ValueError("actor and reviewer must be distinct real actors")

    advisor_py = args.wt / "research/vigilode_release/20261214_production_continuation/advisor.py"
    ext_json = args.wt / "research/vigilode_release/20261214_production_continuation/EXTENSION.json"
    ext = json.loads(ext_json.read_text(encoding="utf-8"))
    node_meta = {n["id"]: n for n in ext["extra"]}[args.node]
    artifact_key = node_meta["artifact"]

    base_head = args.base_head_file.read_text(encoding="utf-8").strip()
    side_head = args.side_head_file.read_text(encoding="utf-8").strip()
    trust_args: list[str] = []
    for pin in load_trust_pins(args.trust_file):
        trust_args.extend(["--trust", pin])

    common = [
        sys.executable, "-B", str(advisor_py),
        "--ledger", str(args.base_ledger),
        "--head", base_head,
        *trust_args,
        "--side", str(args.side_ledger),
        "--side-head", side_head,
    ]

    form_raw = subprocess.check_output([*common, "--form", args.node], text=True)
    event = json.loads(form_raw)

    files = {
        artifact_key: args.artifact_file,
        "review": args.review_file,
        "raw_manifest": args.raw_manifest_file,
        "validation": args.validation_file,
    }
    digests = {}
    for role, path in files.items():
        data = path.read_bytes()
        if not data:
            raise ValueError(f"empty evidence file for {role}: {path}")
        digests[role] = write_blob_atomic(args.side_ledger, data)

    if len(set(digests.values())) != 4:
        raise ValueError(f"4 distinct evidence SHA-256 digests required: {digests}")

    event["commit"] = args.commit
    event["actor"] = args.actor
    event["reviewer"] = args.reviewer
    event["decision"] = args.decision
    event["severity"] = args.severity
    event["evidence"] = digests

    canonical_bytes = json.dumps(
        event, sort_keys=True, separators=(",", ":"), ensure_ascii=False, allow_nan=False
    ).encode("utf-8")

    with tempfile.NamedTemporaryFile("wb", suffix=".json", delete=False) as tf:
        tf.write(canonical_bytes)
        tmp_path = Path(tf.name)

    try:
        preview = json.loads(subprocess.check_output([*common, "--preview", str(tmp_path)], text=True))
    finally:
        tmp_path.unlink(missing_ok=True)

    # Re-verify heads did not move before exclusive write
    assert args.base_head_file.read_text(encoding="utf-8").strip() == base_head
    assert args.side_head_file.read_text(encoding="utf-8").strip() == side_head

    idx = preview["side_count"] - 1
    target_json = args.side_ledger / f"{idx:05d}.json"
    write_exclusive_fsync(target_json, canonical_bytes)

    new_side_head = preview["side_head"]
    verified = json.loads(subprocess.check_output([
        sys.executable, "-B", str(advisor_py),
        "--ledger", str(args.base_ledger),
        "--head", base_head,
        *trust_args,
        "--side", str(args.side_ledger),
        "--side-head", new_side_head,
    ], text=True))
    assert verified["side_head"] == new_side_head
    assert verified["side_count"] == preview["side_count"]

    tmp_head = args.side_head_file.with_suffix(".txt.tmp")
    with open(tmp_head, "w", encoding="utf-8") as fh:
        fh.write(new_side_head + "\n")
        fh.flush()
        os.fsync(fh.fileno())
    os.replace(tmp_head, args.side_head_file)

    print(json.dumps({
        "recorded_node": args.node,
        "decision": args.decision,
        "severity": args.severity,
        "reviewer": args.reviewer,
        "prev_side_head": side_head,
        "new_side_head": new_side_head,
        "side_count": verified["side_count"],
        "original_count": verified["original_count"],
        "ready_research": verified["ready_research"],
        "invalid": verified["invalid"],
        "stopped": verified["stopped"],
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
