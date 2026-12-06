#!/usr/bin/env python3
"""Standalone, zero-dependency external audit verifier for VIGILODE-ADV-BENCH-20261206.

Runs out-of-the-box after `git clone` (or inside a git-less archive) using only
Python 3 stdlib, without needing `/home/cosmosapjw/vigilode-preserved/`.

Verifies:
  1. All 20 frozen benchmark artifacts match TRACEABILITY.json & EXTERNAL_AUDIT_MANIFEST.json.
  2. All 4 compressed `.xz` raw evidence bundles match expected compressed AND
     uncompressed SHA-256 digests (including all 185 exported Suite D MOL operator files).
  3. Direct raw-data invariants on decompressed RAW_RUNS.jsonl & REFERENCES.json:
     - exact 3,176 rows and 0 duplicate (case_id, arm, rtol, timing_mode) keys,
     - uniform wall_cap_s enforcement across every warm non-MOL non-iopt0 COMPLETE_OK row
       (confirming exactly the 5 D6_n1600 vigilode_w6_c3_jvp overruns),
     - 34 temporal dual references with 0 Rodas5P references/fallbacks.
  4. Deterministic end-to-end regeneration of RESULT.json and COUNTEREXAMPLE_LEDGER.json
     by executing `aggregate.py --raw-file raw_evidence/RAW_RUNS.jsonl.xz` into a temporary
     directory and asserting exact structural equality (excluding `generated_utc`).
  5. All 60/60 immutable protected pins via `verify_immutable_pins.py`.
  6. Governance non-conflation flags (`official_release = "HOLD"`, `original_G0_achieved = false`,
     `production_default_changed = false`, `no_wave07 = true`, `timing_authority = "diagnostic_only"`).
  7. When `.git` is present, confirms zero changes outside `benchmarks/adversarial_v03_exp2/`
     and `research/vigilode_release/20261206_adversarial_bench/` since solver baseline
     `3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b`.
"""

from __future__ import annotations

import hashlib
import io
import json
import lzma
import math
import os
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from typing import Any

SOLVER_BASELINE_COMMIT = "3c7a34b16c233ef834cf6ee23d2c6fa2dec2295b"
ALLOWED_PREFIXES = (
    "benchmarks/adversarial_v03_exp2/",
    "research/vigilode_release/20261206_adversarial_bench/",
)


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def check_governance(obj: dict[str, Any], label: str) -> None:
    expected = {
        "official_release": "HOLD",
        "original_G0_achieved": False,
        "production_default_changed": False,
        "no_wave07": True,
        "timing_authority": "diagnostic_only",
        "external_wins_substitute_for_G0": False,
    }
    for k, v in expected.items():
        actual = obj.get(k)
        if actual != v:
            raise AssertionError(f"Governance mismatch in {label}.{k}: {actual!r} != {v!r}")


def main() -> int:
    res_dir = Path(__file__).resolve().parent
    repo_root = Path(__file__).resolve().parents[3]
    raw_dir = res_dir / "raw_evidence"

    manifest = json.loads((res_dir / "EXTERNAL_AUDIT_MANIFEST.json").read_text(encoding="utf-8"))
    trace = json.loads((res_dir / "TRACEABILITY.json").read_text(encoding="utf-8"))
    protocol = json.loads((res_dir / "PROTOCOL_MANIFEST.json").read_text(encoding="utf-8"))
    committed_result = json.loads((res_dir / "RESULT.json").read_text(encoding="utf-8"))
    committed_ce = json.loads((res_dir / "COUNTEREXAMPLE_LEDGER.json").read_text(encoding="utf-8"))

    # 1. Governance non-conflation invariants
    check_governance(manifest["governance"], "EXTERNAL_AUDIT_MANIFEST.governance")
    check_governance(trace["governance"], "TRACEABILITY.governance")
    check_governance(committed_result["governance"], "RESULT.governance")

    # 2. Verify all 20 frozen benchmark artifacts (19 in TRACEABILITY.json + TRACEABILITY.json itself)
    frozen_checked = 0
    for rel, m_spec in manifest["frozen_benchmark_artifacts"].items():
        p = res_dir / rel
        if not p.is_file():
            raise FileNotFoundError(f"Missing frozen benchmark artifact: {p}")
        data = p.read_bytes()
        h = sha256_bytes(data)
        if len(data) != m_spec["bytes"] or h != m_spec["sha256"]:
            raise AssertionError(
                f"Frozen artifact mismatch vs EXTERNAL_AUDIT_MANIFEST for {rel}: got ({len(data)}, {h}) vs ({m_spec['bytes']}, {m_spec['sha256']})"
            )
        if rel in trace["tracked_artifacts"]:
            t_spec = trace["tracked_artifacts"][rel]
            if len(data) != t_spec["bytes"] or h != t_spec["sha256"]:
                raise AssertionError(f"Frozen artifact mismatch vs TRACEABILITY for {rel}")
        frozen_checked += 1
    if frozen_checked != 20:
        raise AssertionError(f"Expected 20 frozen benchmark artifacts, verified {frozen_checked}")

    # 3. Verify all 4 compressed `.xz` raw evidence bundles (compressed + decompressed digests)
    decompressed_blobs: dict[str, bytes] = {}
    for xz_name in ("RAW_RUNS.jsonl.xz", "REFERENCES.json.xz", "spec_fixtures.json.xz"):
        p = raw_dir / xz_name
        if not p.is_file():
            raise FileNotFoundError(f"Missing raw evidence archive: {p}")
        cb = p.read_bytes()
        ch = sha256_bytes(cb)
        spec = manifest["raw_evidence"][xz_name]
        if len(cb) != spec["compressed_bytes"] or ch != spec["compressed_sha256"]:
            raise AssertionError(f"Compressed digest mismatch for {xz_name}")
        ub = lzma.decompress(cb)
        uh = sha256_bytes(ub)
        if len(ub) != spec["uncompressed_bytes"] or uh != spec["uncompressed_sha256"]:
            raise AssertionError(f"Uncompressed digest mismatch for {xz_name}")
        t_spec = trace["preserved_artifacts"][spec["traceability_preserved_key"]]
        if len(ub) != t_spec["bytes"] or uh != t_spec["sha256"]:
            raise AssertionError(f"Uncompressed digest mismatch vs TRACEABILITY for {xz_name}")
        decompressed_blobs[xz_name] = ub

    mol_p = raw_dir / "mol_operators.tar.xz"
    mol_cb = mol_p.read_bytes()
    mol_spec = manifest["raw_evidence"]["mol_operators.tar.xz"]
    if len(mol_cb) != mol_spec["compressed_bytes"] or sha256_bytes(mol_cb) != mol_spec["compressed_sha256"]:
        raise AssertionError("Compressed digest mismatch for mol_operators.tar.xz")
    mol_ub = lzma.decompress(mol_cb)
    if len(mol_ub) != mol_spec["uncompressed_tar_bytes"] or sha256_bytes(mol_ub) != mol_spec["uncompressed_tar_sha256"]:
        raise AssertionError("Uncompressed tar digest mismatch for mol_operators.tar.xz")
    mol_expected = manifest["mol_operators_members"]
    mol_seen: set[str] = set()
    with tarfile.open(fileobj=io.BytesIO(mol_ub), mode="r:") as tf:
        for member in tf.getmembers():
            fobj = tf.extractfile(member)
            if fobj is None:
                raise AssertionError(f"Unexpected non-file tar member: {member.name}")
            mb = fobj.read()
            if member.name not in mol_expected:
                raise AssertionError(f"Unexpected mol_operators member: {member.name}")
            es = mol_expected[member.name]
            if len(mb) != es["bytes"] or sha256_bytes(mb) != es["sha256"]:
                raise AssertionError(f"Digest mismatch for mol_operators/{member.name}")
            mol_seen.add(member.name)
    if len(mol_seen) != len(mol_expected) or len(mol_seen) != 185:
        raise AssertionError(f"mol_operators member count mismatch: {len(mol_seen)} vs {len(mol_expected)}")

    # 4. Direct raw-data audit on RAW_RUNS.jsonl & REFERENCES.json
    raw_rows = [
        json.loads(line)
        for line in decompressed_blobs["RAW_RUNS.jsonl.xz"].decode("utf-8").splitlines()
        if line.strip()
    ]
    if len(raw_rows) != 3176:
        raise AssertionError(f"Expected 3176 raw rows, got {len(raw_rows)}")

    seen_keys: set[tuple[str, str, str, str]] = set()
    dup_count = 0
    wall_cap_by_case = {c["id"]: float(c.get("wall_cap_s", 60.0)) for c in protocol.get("cases", [])}
    overruns: list[tuple[str, str, float, float]] = []
    for r in raw_rows:
        key = (
            str(r.get("case_id")),
            str(r.get("arm")),
            f"{float(r.get('rtol', 0.0)):.1e}",
            str(r.get("timing_mode", "warm")),
        )
        if key in seen_keys:
            dup_count += 1
        seen_keys.add(key)

        tmode = r.get("timing_mode", "warm")
        arm = r["arm"]
        cid = r["case_id"]
        term = r.get("terminal_state", "UNKNOWN")
        wcap = wall_cap_by_case.get(cid)
        warm_s = r.get("warm_single_solve_seconds")
        if (
            tmode == "warm"
            and not r.get("mol_case")
            and "iopt0" not in arm
            and term == "COMPLETE_OK"
            and wcap is not None
            and warm_s is not None
            and math.isfinite(float(warm_s))
            and float(warm_s) > wcap
        ):
            overruns.append((cid, arm, float(r.get("rtol", 0.0)), float(warm_s)))

    if dup_count != 0:
        raise AssertionError(f"Found {dup_count} duplicate keys in RAW_RUNS.jsonl")
    if len(overruns) != 5 or any(
        cid != "D6_c5_fisher_kpp_n1600" or arm != "vigilode_w6_c3_jvp"
        for cid, arm, _, _ in overruns
    ):
        raise AssertionError(f"Unexpected wall_cap_s overrun set: {overruns}")

    refs = json.loads(decompressed_blobs["REFERENCES.json.xz"].decode("utf-8"))
    if len(refs) != 34:
        raise AssertionError(f"Expected 34 temporal dual references, got {len(refs)}")
    rodas5p_ref_hits = [
        cid
        for cid, entry in refs.items()
        if any(
            "rodas5p" in str(entry.get(fld, "")).lower()
            for fld in ("source", "ref1_family", "ref2_family")
        )
    ]
    if rodas5p_ref_hits:
        raise AssertionError(f"Found Rodas5P temporal references: {rodas5p_ref_hits}")

    # 5. Deterministic end-to-end regeneration of RESULT.json & COUNTEREXAMPLE_LEDGER.json
    agg_script = repo_root / "benchmarks/adversarial_v03_exp2/orchestrator/aggregate.py"
    with tempfile.TemporaryDirectory(prefix="vigilode_ext_audit_") as tmpdir:
        tmp_path = Path(tmpdir)
        env = dict(os.environ)
        env["VIGILODE_ADV_PRESERVED_DIR"] = "/nonexistent_audit_check"
        proc = subprocess.run(
            [
                sys.executable,
                str(agg_script),
                "--raw-file",
                str(raw_dir / "RAW_RUNS.jsonl.xz"),
                "--output-dir",
                str(tmp_path),
            ],
            capture_output=True,
            text=True,
            env=env,
        )
        if proc.returncode != 0:
            raise RuntimeError(f"aggregate.py failed ({proc.returncode}):\n{proc.stdout}\n{proc.stderr}")

        regen_result = json.loads((tmp_path / "RESULT.json").read_text(encoding="utf-8"))
        regen_ce = json.loads((tmp_path / "COUNTEREXAMPLE_LEDGER.json").read_text(encoding="utf-8"))

        cr_copy = dict(committed_result)
        rr_copy = dict(regen_result)
        cr_copy.pop("generated_utc", None)
        rr_copy.pop("generated_utc", None)
        if cr_copy != rr_copy:
            raise AssertionError("Regenerated RESULT.json does not match committed RESULT.json!")

        cce_copy = dict(committed_ce)
        rce_copy = dict(regen_ce)
        cce_copy.pop("generated_utc", None)
        rce_copy.pop("generated_utc", None)
        if cce_copy != rce_copy:
            raise AssertionError("Regenerated COUNTEREXAMPLE_LEDGER.json does not match committed ledger!")

    # 6. Verify 60/60 immutable protected pins
    pins_script = repo_root / "research/vigilode_release/20261206_owner_decisions/scripts/verify_immutable_pins.py"
    pins_proc = subprocess.run([sys.executable, str(pins_script)], capture_output=True, text=True)
    if pins_proc.returncode != 0:
        raise RuntimeError(f"verify_immutable_pins.py failed ({pins_proc.returncode}):\n{pins_proc.stdout}\n{pins_proc.stderr}")
    pins_res = json.loads(pins_proc.stdout)
    if not pins_res.get("all_match") or pins_res.get("mismatch_count") != 0 or pins_res.get("total_checked_unique_files") != 60:
        raise AssertionError(f"Immutable pins check unexpected: {pins_res}")

    # 7. Git diff scope check since solver baseline (when .git is present)
    git_scope_result: dict[str, Any]
    if (repo_root / ".git").exists():
        diff_proc = subprocess.run(
            ["git", "-C", str(repo_root), "diff", "--name-only", SOLVER_BASELINE_COMMIT, "HEAD"],
            capture_output=True,
            text=True,
            check=True,
        )
        changed = [ln.strip() for ln in diff_proc.stdout.splitlines() if ln.strip()]
        disallowed = [p for p in changed if not p.startswith(ALLOWED_PREFIXES)]
        if disallowed:
            raise AssertionError(f"Disallowed paths changed since {SOLVER_BASELINE_COMMIT}: {disallowed}")
        git_scope_result = {
            "status": "PASS",
            "baseline_commit": SOLVER_BASELINE_COMMIT,
            "changed_files_in_allowed_prefixes": len(changed),
            "disallowed_files": 0,
        }
    else:
        git_scope_result = {"status": "SKIPPED_GITLESS_ARCHIVE"}

    receipt = {
        "schema": "vigilode.adversarial-bench.external-audit-verify-receipt.v1",
        "status": "PASS",
        "repo_root": str(repo_root),
        "governance": manifest["governance"],
        "checks": {
            "frozen_benchmark_artifacts_verified": frozen_checked,
            "raw_evidence_archives_verified": 4,
            "mol_operators_members_verified": len(mol_seen),
            "raw_runs_row_count": len(raw_rows),
            "raw_runs_duplicate_keys": dup_count,
            "uniform_wall_cap_overruns_verified": len(overruns),
            "temporal_references_count": len(refs),
            "rodas5p_temporal_references": len(rodas5p_ref_hits),
            "aggregate_regeneration_exact_match": True,
            "immutable_pins_matched": f"{pins_res['total_checked_unique_files']}/60",
            "git_scope_check": git_scope_result,
        },
    }
    print(json.dumps(receipt, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
