#!/usr/bin/env python3
"""Independent packet verifier for `research/vigilode_release/20261214_autosim_evolution/`.

Validates all 32 required deliverables, SHA-256 manifests (`INPUTS.sha256` and
`OUTPUTS.sha256`), governance invariants (`0.3.0-exp.2 HOLD`, `OQ-6 LOCKED`,
`original_G0_achieved=false`, `production_default_changed=false`, `no_wave07=true`,
`timing_authority=diagnostic_only`), non-summed search-space cardinality, exact
screening proofs, 10 synthetic negative controls, and non-duplicate candidate archive.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

REQUIRED_32_FILES = (
    "CONTRACT.md",
    "BASELINE.json",
    "ENVIRONMENT.json",
    "AUTOSIM_STATUS.json",
    "AUTOSIM_INTEGRATION.md",
    "MODULE_REGISTRY.json",
    "MUTATION_GRAMMAR.json",
    "SEARCH_SPACE.json",
    "DAG.json",
    "DAG_KO.md",
    "THEORY_KO.md",
    "EXACT_SCREEN.json",
    "CANDIDATE_INDEX.jsonl",
    "LINEAGE.json",
    "COVERAGE.json",
    "REJECTIONS.jsonl",
    "ORACLE.json",
    "BENCHMARK_RAW.jsonl",
    "BENCHMARK_SUMMARY.json",
    "PARETO.json",
    "ABLATION.json",
    "COEVOLUTION.json",
    "NEGATIVE_CONTROLS.json",
    "SELF_AUDIT.json",
    "RESULT.json",
    "REPORT_KO.md",
    "HANDOFF_PROMPT_KO.txt",
    "check.sh",
    "rerun.sh",
    "verify.py",
    "INPUTS.sha256",
    "OUTPUTS.sha256",
)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_sha_manifest(manifest_path: Path, base_dir: Path, issues: list[str]) -> int:
    checked = 0
    for lineno, line in enumerate(manifest_path.read_text(encoding="utf-8").splitlines(), 1):
        line = line.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            issues.append(f"{manifest_path.name}:{lineno}: malformed sha256 line")
            continue
        expected, rel = parts[0], parts[1].lstrip("*").strip()
        target = base_dir / rel
        if not target.is_file():
            issues.append(f"{manifest_path.name}:{lineno}: missing file {rel}")
            continue
        actual = sha256_file(target)
        if actual != expected:
            issues.append(f"{manifest_path.name}:{lineno}: sha256 mismatch on {rel}")
        checked += 1
    return checked


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--packet", type=Path, default=Path(__file__).resolve().parent)
    ap.add_argument("--repo-root", type=Path, default=None)
    ap.add_argument("--archive", action="store_true", help="Clean-room archive mode (.git-less)")
    args = ap.parse_args()

    pkt = args.packet.resolve()
    repo_root = args.repo_root.resolve() if args.repo_root else pkt.parents[2]
    issues: list[str] = []

    # 1. Presence of all 32 required deliverables
    for name in REQUIRED_32_FILES:
        if not (pkt / name).is_file():
            issues.append(f"missing required deliverable: {name}")
    if issues:
        print(json.dumps({"ok": False, "issues": issues}, indent=2))
        return 1

    # 2. Verify OUTPUTS.sha256 (relative to pkt) and INPUTS.sha256 (relative to repo_root)
    out_checked = verify_sha_manifest(pkt / "OUTPUTS.sha256", pkt, issues)
    if out_checked < 31:
        issues.append(f"OUTPUTS.sha256 checked only {out_checked} files; expected >= 31")
    in_checked = verify_sha_manifest(pkt / "INPUTS.sha256", repo_root, issues)
    if in_checked < 5:
        issues.append(f"INPUTS.sha256 checked only {in_checked} files; expected >= 5")

    # 3. Governance lock checks on RESULT.json
    res = json.loads((pkt / "RESULT.json").read_text(encoding="utf-8"))
    gov = res.get("governance", {})
    if gov.get("official_release") != "0.3.0-exp.2 HOLD":
        issues.append("official_release must remain '0.3.0-exp.2 HOLD'")
    if gov.get("oq6_locked") is not True:
        issues.append("oq6_locked must remain true")
    if gov.get("original_G0_achieved") is not False:
        issues.append("original_G0_achieved must remain false (dev-only campaign)")
    if gov.get("production_default_changed") is not False:
        issues.append("production_default_changed must remain false")
    if gov.get("no_wave07") is not True:
        issues.append("no_wave07 must remain true")
    if gov.get("timing_authority") != "diagnostic_only":
        issues.append("timing_authority must remain 'diagnostic_only'")

    # 4. Search space non-summation check
    sp = json.loads((pkt / "SEARCH_SPACE.json").read_text(encoding="utf-8"))
    if sp.get("typed_questions") != 20650245 or sp.get("powerset_questions") != 2960130048:
        issues.append("SEARCH_SPACE.json cardinality mismatch")
    if sp.get("known_overlap_questions") != 19746885:
        issues.append("SEARCH_SPACE.json overlap mismatch")
    if sp.get("exact_union_questions") != 20650245 + 2960130048 - 19746885:
        issues.append("SEARCH_SPACE.json union mismatch")

    # 5. Exact screen check (100% unique canonical tableaux + non-zero stability rejections)
    ex = json.loads((pkt / "EXACT_SCREEN.json").read_text(encoding="utf-8"))
    if (
        ex.get("total_proposals_screened", 0) < 4096
        or ex.get("unique_canonical_tableaux", 0) < 4096
        or ex.get("proved_exact_order3_and_l_stable", 0) < 1024
        or ex.get("rejected_stability", 0) < 1
    ):
        issues.append("EXACT_SCREEN.json screening/uniqueness/stability thresholds not met")
    if any(b.get("passed_screen") for b in ex.get("historical_rdi_blindspots", [])):
        issues.append("historical RDI blind-spot counterexample passed exact screen!")

    # 6. Negative controls
    nc = json.loads((pkt / "NEGATIVE_CONTROLS.json").read_text(encoding="utf-8"))
    if not nc.get("all_controls_caught") or nc.get("total_controls", 0) < 10:
        issues.append("NEGATIVE_CONTROLS.json did not catch all >= 10 controls")

    # 7. Candidate index non-duplication & false-success exclusion
    seen = set()
    admitted = 0
    for lineno, line in enumerate((pkt / "CANDIDATE_INDEX.jsonl").read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        row = json.loads(line)
        cid = row.get("candidate_id")
        if not cid or cid in seen:
            issues.append(f"CANDIDATE_INDEX.jsonl:{lineno}: duplicate or empty candidate_id")
        seen.add(cid)
        if row.get("false_success") and row.get("passed_hard_gates"):
            issues.append(f"CANDIDATE_INDEX.jsonl:{lineno}: false_success marked passed_hard_gates")
        if row.get("passed_hard_gates"):
            admitted += 1
    if len(seen) < 1024:
        issues.append(f"CANDIDATE_INDEX.jsonl has only {len(seen)} unique candidates (< 1024)")

    # 8. OQ-6 exclusion scan in repo_root
    protected_found = [
        str(p.relative_to(repo_root))
        for p in repo_root.rglob("*")
        if ".git" not in p.parts and ("holdout" in p.name.lower() or "confirmatory" in p.name.lower())
    ]
    if protected_found:
        issues.append(f"OQ-6 violation: protected files present: {protected_found[:5]}")

    summary = {
        "ok": len(issues) == 0,
        "archive_mode": bool(args.archive),
        "deliverables_verified": len(REQUIRED_32_FILES),
        "inputs_sha_checked": in_checked,
        "outputs_sha_checked": out_checked,
        "unique_candidates": len(seen),
        "admitted_candidates": admitted,
        "negative_controls": nc.get("total_controls"),
        "issues": issues,
    }
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0 if summary["ok"] else 1


if __name__ == "__main__":
    sys.exit(main())
