#!/usr/bin/env python3
"""Verifier for successor execution unit VIGILODE-REFEREE-EXEC-20261207 (stdlib only)."""
import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BASE_SHA = "1767df2f130884644b079cd5b91c7aa3756bd510"
GOVERNANCE = {
    "official_release": "HOLD",
    "original_G0_achieved": False,
    "production_default_changed": False,
    "no_wave07": True,
    "timing_authority": "diagnostic_only",
    "external_wins_substitute_for_G0": False,
}
VALID_TAGS = {"D", "I", "A", "T", "N", "P", "C", "O"}
READONLY_PATHS = [
    "research/referee_loop_20261207",
    "benchmarks/adversarial_v03_exp2",
    "research/vigilode_release/20261206_adversarial_bench",
    "crates/vigilode-bench",
    "Cargo.lock",
    "rust-toolchain.toml",
    "CLAUDE.md",
    "AGENTS.md",
    "research/LEDGER.jsonl",
]

checks = []


def check(name, ok, detail=""):
    checks.append({"check": name, "ok": bool(ok), "detail": str(detail)[:300]})


def main() -> int:
    # 1. Upstream handoff verifier still passes
    r_up = subprocess.run(
        [sys.executable, "research/referee_loop_20261207/verify_run.py"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    try:
        up_json = json.loads(r_up.stdout)
        check("referee_loop_20261207/verify_run.py PASS", r_up.returncode == 0 and up_json.get("status") == "PASS", up_json.get("status"))
    except Exception as exc:  # noqa: BLE001
        check("referee_loop_20261207/verify_run.py PASS", False, f"{exc}: {r_up.stdout[:120]}")

    # 2. Read-only paths byte-identical to BASE_SHA and clean
    for rel in READONLY_PATHS:
        diff = subprocess.run(["git", "diff", "--quiet", BASE_SHA, "--", rel], cwd=ROOT)
        check(f"readonly diff clean: {rel}", diff.returncode == 0, f"exit={diff.returncode}")
        untracked = subprocess.run(
            ["git", "status", "--porcelain", "--", rel],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        check(f"readonly status clean: {rel}", untracked.stdout.strip() == "", untracked.stdout[:120])

    # 3. Immutable pins 60/60
    r_pins = subprocess.run(
        [sys.executable, "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    try:
        pins = json.loads(r_pins.stdout)
        check("immutable pins 60/60", pins.get("all_match") is True and pins.get("mismatch_count") == 0, f"{pins.get('total_checked_unique_files')} files, {pins.get('mismatch_count')} mismatches")
    except Exception as exc:  # noqa: BLE001
        check("immutable pins 60/60", False, exc)

    # 3b. Direct SHA-256 check of SELECTED_EPOCH_V2_BASELINE.json (16 lineage + 104 crates delta + lib.rs; closes R2-REV-04)
    ep2_path = ROOT / "research/vigilode_release/20261206_owner_decisions/source_pins/SELECTED_EPOCH_V2_BASELINE.json"
    ep2 = json.loads(ep2_path.read_text())
    ep2_mismatches = []
    ep2_checked = 0
    for group in ("epoch_v1_lineage_files", "crates_delta_since_472004029"):
        entries = ep2[group]
        items = entries.items() if isinstance(entries, dict) else [(e["path"], e) for e in entries]
        for rel, spec in items:
            ep2_checked += 1
            p = ROOT / rel
            if not p.is_file():
                ep2_mismatches.append(f"missing:{rel}")
                continue
            expected = spec["sha256"] if isinstance(spec, dict) else spec
            actual = hashlib.sha256(p.read_bytes()).hexdigest()
            if actual != expected:
                ep2_mismatches.append(f"sha:{rel}")
    lib_rs = ROOT / "crates/rodas5p-integrators/src/lib.rs"
    ep2_checked += 1
    if hashlib.sha256(lib_rs.read_bytes()).hexdigest() != ep2["lib_rs_raw_sha256"]:
        ep2_mismatches.append("sha:crates/rodas5p-integrators/src/lib.rs")
    check("epoch_v2 baseline 120+1 files sha256", len(ep2_mismatches) == 0, f"checked={ep2_checked}, mismatches={ep2_mismatches[:5]}")

    # 4. Core unit files parse and carry unchanged governance
    for name in ("OWNER_OPEN_QUESTIONS_20261207.json", "RUN.json"):
        p = HERE / name
        try:
            doc = json.loads(p.read_text())
            check(f"{name} parses", True)
            check(f"{name} governance unchanged", doc.get("governance") == GOVERNANCE, doc.get("governance"))
        except Exception as exc:  # noqa: BLE001
            check(f"{name} parses", False, exc)

    check("VALIDATION_MATRIX.md present", (HERE / "VALIDATION_MATRIX.md").is_file())

    # 5. Check every recorded node in RUN.json
    run = json.loads((HERE / "RUN.json").read_text())
    for node in run.get("nodes", []):
        nid = node.get("node_id", "<missing>")
        check(f"{nid} PREREGISTRATION.md present", (HERE / nid / "PREREGISTRATION.md").is_file())
        claims = node.get("claims", [])
        check(f"{nid} claims non-empty and valid D/I/A/T/N/P/C/O tags", bool(claims) and all(c.get("status") in VALID_TAGS for c in claims), [c.get("status") for c in claims])
        for rel, expected in node.get("data_files", {}).items():
            fp = ROOT / rel
            if not fp.is_file():
                check(f"{nid} data sha256 {rel}", False, "missing")
            else:
                actual = hashlib.sha256(fp.read_bytes()).hexdigest()
                check(f"{nid} data sha256 {rel}", actual == expected, actual)

    # 6. Any JSON under HERE with a governance field must match GOVERNANCE
    for jf in sorted(HERE.rglob("*.json")):
        try:
            doc = json.loads(jf.read_text())
        except Exception as exc:  # noqa: BLE001
            check(f"json parse {jf.relative_to(HERE)}", False, exc)
            continue
        if isinstance(doc, dict) and "governance" in doc:
            check(f"governance unchanged in {jf.relative_to(HERE)}", doc["governance"] == GOVERNANCE, doc["governance"])

    status = "PASS" if all(c["ok"] for c in checks) else "FAIL"
    print(json.dumps({
        "schema": "vigilode.referee-exec-20261207.verify.v1",
        "status": status,
        "checks": len(checks),
        "failed": [c for c in checks if not c["ok"]],
    }, indent=1))
    return 0 if status == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
