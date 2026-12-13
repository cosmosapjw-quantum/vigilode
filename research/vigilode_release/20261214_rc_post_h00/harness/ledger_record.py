#!/usr/bin/env python3
"""Trust-pin-aware helper to record verified DAG node events into the external track.py ledger.

Never invents owner approvals: owner/manual nodes require explicit pre-pinned
receipts in --trust-file (one 64-hex canonical digest per line).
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

ACTOR_DEV = "antigravity-dag-dev-v1"


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def load_trust_pins(trust_file: Path | None) -> list[str]:
    if not trust_file or not trust_file.exists():
        return []
    return [line.strip() for line in trust_file.read_text(encoding="utf-8").splitlines() if line.strip()]


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--wt", type=Path, required=True)
    ap.add_argument("--ledger", type=Path, required=True)
    ap.add_argument("--head-file", type=Path, required=True)
    ap.add_argument("--trust-file", type=Path, default=None)
    ap.add_argument("--node", required=True)
    ap.add_argument("--commit", required=True)
    ap.add_argument("--artifact-file", type=Path, required=True)
    ap.add_argument("--review-file", type=Path, required=True)
    ap.add_argument("--raw-manifest-file", type=Path, required=True)
    ap.add_argument("--validation-file", type=Path, required=True)
    ap.add_argument("--summary", required=True)
    ap.add_argument("--decision", default="PASS", choices=["PASS", "REPAIR", "REOPEN", "HALT"])
    ap.add_argument("--severity", default="NONE", choices=["NONE", "MINOR", "MAJOR", "BLOCKER"])
    ap.add_argument("--actor", default=ACTOR_DEV)
    ap.add_argument("--print-digest-only", action="store_true")
    args = ap.parse_args()

    track_py = args.wt / "research/vigilode_release/20261213_rc_production_dag/track.py"
    dag_json = args.wt / "research/vigilode_release/20261213_rc_production_dag/DAG.json"
    dag = json.loads(dag_json.read_text(encoding="utf-8"))
    node_meta = {n["id"]: n for n in dag["nodes"]}[args.node]
    artifact_key = node_meta["artifact"]

    head = args.head_file.read_text(encoding="utf-8").strip()
    trust_pins = load_trust_pins(args.trust_file)
    trust_args: list[str] = []
    for pin in trust_pins:
        trust_args.extend(["--trust", pin])

    form_cmd = [
        sys.executable, "-B", str(track_py),
        "--ledger", str(args.ledger),
        "--head", head,
        *trust_args,
        "--form", args.node,
    ]
    form_raw = subprocess.check_output(form_cmd, text=True)
    event = json.loads(form_raw)

    files = {
        artifact_key: args.artifact_file,
        "review": args.review_file,
        "raw_manifest": args.raw_manifest_file,
        "validation": args.validation_file,
    }
    digests = {}
    for k, p in files.items():
        data = p.read_bytes()
        if not data:
            raise ValueError(f"empty evidence file for {k}: {p}")
        h = sha256_bytes(data)
        blob = args.ledger / f"{h}.blob"
        if not args.print_digest_only:
            if blob.exists():
                if sha256_bytes(blob.read_bytes()) != h:
                    raise ValueError(f"corrupted existing blob {blob}")
            else:
                tmp = args.ledger / f".{h}.blob.tmp.{os.getpid()}"
                tmp.write_bytes(data)
                os.replace(tmp, blob)
        digests[k] = h

    if len(set(digests.values())) != 4:
        raise ValueError(f"evidence digests must be 4 distinct SHA-256 values: {digests}")

    event["decision"] = args.decision
    event["commit"] = args.commit
    event["actor"] = args.actor
    event["evidence"] = digests
    event["summary"] = args.summary
    event["severity"] = args.severity

    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as tf:
        json.dump(event, tf, ensure_ascii=False, sort_keys=True, indent=2)
        tf.write("\n")
        tmp_event = Path(tf.name)

    try:
        if args.print_digest_only:
            dig = subprocess.check_output(
                [sys.executable, "-B", str(track_py), "--digest", str(tmp_event)],
                text=True,
            ).strip()
            print(dig)
            return
        rec_cmd = [
            sys.executable, "-B", str(track_py),
            "--ledger", str(args.ledger),
            "--head", head,
            *trust_args,
            "--record", str(tmp_event),
        ]
        out = subprocess.check_output(rec_cmd, text=True)
    finally:
        tmp_event.unlink(missing_ok=True)

    report = json.loads(out)
    new_head = report["head"]
    tmp_head = args.head_file.with_suffix(".txt.tmp")
    tmp_head.write_text(new_head + "\n", encoding="utf-8")
    os.replace(tmp_head, args.head_file)
    print(json.dumps({
        "recorded_node": args.node,
        "decision": args.decision,
        "prev_head": head,
        "new_head": new_head,
        "records": report["records"],
        "ready_development": report["ready_development"],
        "requires_action": report["requires_action"],
        "stopped": report["stopped"],
    }, indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
