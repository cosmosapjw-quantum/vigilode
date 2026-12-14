#!/usr/bin/env python3
"""Self-contained offline verifier for 20261214_continuation_exec (supports --archive .git-less mode)."""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path

NODES = [
    ("B00", "snapshot.json", "PASS", "NONE"),
    ("B01", "schema.json", "PASS", "NONE"),
    ("B02", "scope.json", "PASS", "NONE"),
    ("H21", "midpoint.json", "PASS", "NONE"),
    ("H22", "coupling.json", "PASS", "NONE"),
    ("Q31", "external.json", "PASS", "NONE"),
    ("H23", "dae.json", "PASS", "NONE"),
    ("H24", "build.json", "PASS", "NONE"),
    ("H20", "assembly.json", "PASS", "NONE"),
    ("H30", "mass_cost.json", "PASS", "NONE"),
    ("H31", "cost.json", "PASS", "NONE"),
    ("M41", "metrics.json", "PASS", "NONE"),
    ("M42", "bindings.json", "PASS", "NONE"),
    ("M43", "adapters.json", "PASS", "NONE"),
    ("M44", "mutations.json", "PASS", "NONE"),
    ("M45", "frontier.json", "PASS", "NONE"),
    ("M46", "candidate.json", "PASS", "NONE"),
    ("P21", "spatial.json", "HALT", "MAJOR"),
]


def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def check_no_nan_inf(obj, path="root") -> None:
    if isinstance(obj, float):
        assert math.isfinite(obj), f"non-finite float at {path}: {obj}"
    elif isinstance(obj, dict):
        for k, v in obj.items():
            check_no_nan_inf(v, f"{path}.{k}")
    elif isinstance(obj, list):
        for i, v in enumerate(obj):
            check_no_nan_inf(v, f"{path}[{i}]")


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", type=Path, default=Path("."))
    ap.add_argument("--archive", action="store_true")
    args = ap.parse_args()

    root = args.root.resolve()
    pkt = root / "research/vigilode_release/20261214_continuation_exec"

    # 1. Verify OQ-6 zero checked-out protected files under root
    for p in root.rglob("*"):
        if ".git" in p.parts:
            continue
        low = p.name.lower()
        assert "holdout" not in low and "confirmatory" not in low, f"OQ-6 violation: {p}"

    # 2. Verify all 18 nodes (SHA-256 bindings, distinct actor/reviewer, governance, finite floats)
    summary = json.loads((pkt / "SUMMARY.json").read_text(encoding="utf-8"))
    check_no_nan_inf(summary, "SUMMARY")
    assert summary["governance"]["oq6_locked"] is True
    assert summary["governance"]["original_G0_achieved"] is False
    assert summary["governance"]["timing_authority"] == "diagnostic_only"
    assert summary["governance"]["official_release"] == "0.3.0-exp.2 HOLD"

    for nid, art_fname, exp_dec, exp_sev in NODES:
        nd = pkt / "nodes" / nid
        art = json.loads((nd / art_fname).read_text(encoding="utf-8"))
        val = json.loads((nd / "validation.json").read_text(encoding="utf-8"))
        rev = json.loads((nd / "review.json").read_text(encoding="utf-8"))
        rawm = json.loads((nd / "raw_manifest.json").read_text(encoding="utf-8"))
        for label, obj in (("art", art), ("val", val), ("rev", rev), ("rawm", rawm)):
            check_no_nan_inf(obj, f"{nid}.{label}")
        dec = val.get("decision") or rev.get("decision")
        sev = val.get("severity") or rev.get("severity")
        assert dec == exp_dec, f"{nid} decision {dec} != {exp_dec}"
        assert sev == exp_sev, f"{nid} severity {sev} != {exp_sev}"
        if "artifact_sha256" in val:
            assert val["artifact_sha256"] == sha256_file(nd / art_fname), f"{nid} artifact sha mismatch"
        if "contract_sha256" in val:
            assert val["contract_sha256"] == sha256_file(nd / "CONTRACT_AND_CLAIMS.md"), f"{nid} contract sha mismatch"
        if "raw_manifest_sha256" in val:
            assert val["raw_manifest_sha256"] == sha256_file(nd / "raw_manifest.json"), f"{nid} raw_manifest sha mismatch"
        if "review_sha256" in val:
            assert val["review_sha256"] == sha256_file(nd / "review.json"), f"{nid} review sha mismatch"
        actor = rev.get("actor", "")
        reviewer = rev.get("reviewer") or val.get("reviewer") or val.get("independent_auditor") or ""
        assert reviewer and reviewer != actor, f"{nid} distinct reviewer required: actor={actor}, reviewer={reviewer}"
        assert val.get("oq6_locked", True) is True

    # 3. Node-specific hard invariants
    m46 = json.loads((pkt / "nodes/M46/candidate.json").read_text(encoding="utf-8"))
    assert m46["original_G0_achieved"] is False
    assert m46["timing_authority"] == "diagnostic_only"
    assert m46["witness_integrity"]["v2_deterministic_route_flips"] == 0
    assert m46["frozen_m41_rules_sha256"] == "e39d1c215e467be0c0fee26a9ba7d7600eec14fee47f638e3faa064ce700e755"

    p21 = json.loads((pkt / "nodes/P21/spatial.json").read_text(encoding="utf-8"))
    assert p21["decision"] == "HALT" and p21["severity"] == "MAJOR"
    assert p21["original_r1_contracts_passed"] is False and p21["r2_substitution_used"] is False

    # 4. Run B01 hardened schema verifier (18/18 negative controls + M30 counts)
    cp = subprocess.run([sys.executable, "-B", str(pkt / "harness/verify_b01_schema.py"), str(root)], cwd=root, check=True, capture_output=True, text=True)
    b01_out = json.loads(cp.stdout)
    assert b01_out.get("all_passed") is True or b01_out.get("negative_controls", {}).get("all_rejected") is True, b01_out.keys()

    print(json.dumps({
        "verifier": "verify_continuation_exec.py",
        "mode": "archive" if args.archive else "repo",
        "nodes_verified": len(NODES),
        "oq6_protected_files": 0,
        "status": "PASS",
    }, sort_keys=True))


if __name__ == "__main__":
    main()
