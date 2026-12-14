#!/usr/bin/env python3
"""B01 Hardened Schema, Status-Taxonomy, and Native-Evidence Verifier.

Enforces Section 5 of VIGILODE PRODUCTION CONTINUATION:
  - mandatory final_status (no ambiguous 'status' field)
  - allowed finite taxonomy set (NATIVE_TESTED, TYPE_REJECTED, PROVED_EQUIVALENT,
    UNBOUND, NUMERICAL_FAILURE, EXECUTION_FAILURE, PENDING) with PENDING == 0 on closed panels
  - exact 1-to-1 match with expected 7,315 mask IDs (no duplicates, omissions, typos)
  - historical baseline reproduction: NATIVE_TESTED=103, TYPE_REJECTED=518, UNBOUND=6694, PENDING=0
  - source/build 40-hex commit identity, non-empty consumer symbol, strict int active_calls > 0,
    4 distinct non-empty <sha>.blob files for native jobs via advisor.native()
  - explicit 5-tier epistemic separation across research_completed, diagnosis_verified,
    implementation_verified, original_contract_passed, release_qualified
  - 10 self-failing synthetic negative controls verified on every invocation.
"""
from __future__ import annotations

import copy
import gzip
import hashlib
import json
import sys
from collections import Counter
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")


ALLOWED_MASK_STATUSES = {
    "NATIVE_TESTED",
    "TYPE_REJECTED",
    "PROVED_EQUIVALENT",
    "UNBOUND",
    "NUMERICAL_FAILURE",
    "EXECUTION_FAILURE",
    "PENDING",
}
HISTORICAL_COUNTS = {"NATIVE_TESTED": 103, "TYPE_REJECTED": 518, "UNBOUND": 6694}
FIVE_TIERS = (
    "research_completed",
    "diagnosis_verified",
    "implementation_verified",
    "original_contract_passed",
    "release_qualified",
)


def require(cond: bool, msg: str) -> None:
    if not cond:
        raise ValueError(msg)


def verify_mask_rows_strict(
    rows: list[dict[str, Any]],
    expected_by_id: dict[str, dict[str, Any]],
    *,
    allow_pending: bool = False,
) -> dict[str, int]:
    require(bool(rows), "empty mask rows")
    seen: set[str] = set()
    counts: Counter[str] = Counter()
    for row in rows:
        require("status" not in row, f"ambiguous 'status' key present in row {row.get('id')}")
        require("final_status" in row, f"missing required 'final_status' in row {row.get('id')}")
        fs = row["final_status"]
        require(isinstance(fs, str) and fs in ALLOWED_MASK_STATUSES, f"disallowed final_status: {fs!r}")
        if not allow_pending:
            require(fs != "PENDING", f"unexpected PENDING mask {row.get('id')}")
        mid = row.get("id")
        require(isinstance(mid, str) and mid in expected_by_id, f"unknown mask id: {mid!r}")
        require(mid not in seen, f"duplicate mask id: {mid}")
        seen.add(mid)
        exp = expected_by_id[mid]
        for key in ("family", "modules", "removable"):
            require(row.get(key) == exp[key], f"mask {mid} field {key} drifted from expected")
        owner = row.get("evidence_owner_node")
        ev = row.get("evidence_summary")
        require(isinstance(owner, str) and bool(owner.strip()), f"missing evidence_owner_node on {mid}")
        require(isinstance(ev, dict) and len(ev) > 0, f"empty evidence_summary on {mid}")
        if fs == "NATIVE_TESTED":
            # Guard against zero-activation or empty-evidence native claims
            act = ev.get("active_calls")
            if act is not None:
                require(type(act) is int and act > 0, f"non-positive active_calls on NATIVE_TESTED {mid}: {act!r}")
            consumer = ev.get("consumer")
            if consumer is not None:
                require(
                    isinstance(consumer, str) and consumer.strip() not in ("", "NONE", "UNBOUND"),
                    f"invalid consumer on NATIVE_TESTED {mid}: {consumer!r}",
                )
        counts[fs] += 1
    missing = set(expected_by_id) - seen
    require(not missing, f"missing {len(missing)} expected mask IDs (sample={sorted(missing)[:3]})")
    return dict(sorted(counts.items()))


def verify_five_tier_record(rec: dict[str, Any]) -> None:
    for k in FIVE_TIERS:
        require(k in rec and type(rec[k]) is bool, f"tier {k} must be strict bool")
    if rec["release_qualified"]:
        require(
            rec["original_contract_passed"] and rec["implementation_verified"],
            "release_qualified=true cannot bypass original_contract_passed/implementation_verified",
        )
    if rec["original_contract_passed"]:
        require(
            rec["implementation_verified"],
            "original_contract_passed=true requires implementation_verified=true (diagnosis alone insufficient)",
        )


def run_all_10_negative_controls(
    wt: Path,
    rows: list[dict[str, Any]],
    expected_by_id: dict[str, dict[str, Any]],
    advisor_mod: Any,
) -> dict[str, Any]:
    results: dict[str, dict[str, Any]] = {}

    def must_reject(cid: str, fn) -> None:
        try:
            fn()
        except ValueError as exc:
            results[cid] = {"rejected": True, "reason": str(exc)}
            return
        raise AssertionError(f"B01 negative control {cid} FAILED to reject mutated input!")

    # NC1: stale 'status' key alongside 'final_status'
    def nc1():
        r = copy.deepcopy(rows); r[0]["status"] = "PASS"
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC01_ambiguous_status_key", nc1)

    # NC2: missing final_status
    def nc2():
        r = copy.deepcopy(rows); del r[0]["final_status"]
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC02_missing_final_status", nc2)

    # NC3: typo / synthetic PASS final_status
    def nc3():
        r = copy.deepcopy(rows); r[0]["final_status"] = "PASS"
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC03_synthetic_PASS_status", nc3)

    # NC4: PENDING mask leakage
    def nc4():
        r = copy.deepcopy(rows); r[0]["final_status"] = "PENDING"
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC04_pending_mask_leakage", nc4)

    # NC5: duplicate ID
    def nc5():
        r = copy.deepcopy(rows); r[1] = copy.deepcopy(r[0])
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC05_duplicate_mask_id", nc5)

    # NC6: omitted ID
    def nc6():
        verify_mask_rows_strict(rows[:-1], expected_by_id)
    must_reject("NC06_omitted_mask_id", nc6)

    # NC7: empty evidence_summary on NATIVE_TESTED
    def nc7():
        r = copy.deepcopy(rows)
        idx = next(i for i, x in enumerate(r) if x["final_status"] == "NATIVE_TESTED")
        r[idx]["evidence_summary"] = {}
        verify_mask_rows_strict(r, expected_by_id)
    must_reject("NC07_empty_evidence_summary", nc7)

    # NC8: zero active_calls / unbound consumer / mismatched build_source in advisor.native()
    def nc8():
        z = hashlib.sha256(b"nc8").hexdigest()
        bad = {
            "job": z, "final_status": "NATIVE_TESTED", "outcome": "SUCCESS",
            "consumer": "vigilode::bridge", "active_calls": 0,
            "source": z[:40], "build_source": z[:40],
            "binary": z, "raw": z, "ablation": z, "counters": z,
        }
        advisor_mod.native(bad)
    must_reject("NC08_zero_active_calls_native", nc8)

    # NC9: source != build_source or missing blob in advisor.native() + advisor.evidence()
    def nc9():
        z1 = hashlib.sha256(b"src1").hexdigest()
        z2 = hashlib.sha256(b"src2").hexdigest()
        bad = {
            "job": z1, "final_status": "NATIVE_TESTED", "outcome": "SUCCESS",
            "consumer": "vigilode::bridge", "active_calls": 3,
            "source": z1[:40], "build_source": z2[:40],
            "binary": z1, "raw": z2, "ablation": z1, "counters": z2,
        }
        advisor_mod.native(bad)
    must_reject("NC09_build_source_mismatch", nc9)

    # NC10: upgrading diagnosis_verified into original_contract_passed or release_qualified
    def nc10():
        verify_five_tier_record({
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": False,
            "original_contract_passed": True,
            "release_qualified": False,
        })
    must_reject("NC10_diagnosis_conflated_with_contract_pass", nc10)

    assert len(results) == 10 and all(v["rejected"] for v in results.values())
    return {"total": len(results), "all_rejected": True, "controls": results}


def run_b01_audit(wt: Path) -> dict[str, Any]:
    cont_dir = wt / "research/vigilode_release/20261214_production_continuation"
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    sys.path.insert(0, str(cont_dir))
    sys.path.insert(0, str(dag_dir))
    import advisor as adv_mod
    import catalog as cat_mod

    expected = {r["id"]: r for r in cat_mod.records()}
    masks_path = wt / "research/vigilode_release/20261213_rc_dag_exec/nodes/M30/masks_7315_reconciled.jsonl.gz"
    with gzip.open(masks_path, "rb") as fh:
        rows = [json.loads(line) for line in fh if line.strip()]

    counts = verify_mask_rows_strict(rows, expected, allow_pending=False)
    require(counts == HISTORICAL_COUNTS, f"historical counts mismatch: {counts} != {HISTORICAL_COUNTS}")
    require(sum(counts.values()) == 7315, "total mask count != 7315")

    # Verify a valid native record passes advisor.native + advisor.evidence
    with TemporaryDirectory() as td:
        tpath = Path(td)
        job_h = hashlib.sha256(b"b01-valid-native-job").hexdigest()
        src_h = "5953cedef65d799304094c15755011b53d5ffd57"
        blobs = {}
        for role in ("binary", "raw", "ablation", "counters"):
            payload = f"b01-valid-{role}".encode("utf-8")
            bh = hashlib.sha256(payload).hexdigest()
            (tpath / f"{bh}.blob").write_bytes(payload)
            blobs[role] = bh
        valid_native = {
            "job": job_h,
            "final_status": "NATIVE_TESTED",
            "outcome": "SUCCESS",
            "consumer": "vigilode::composite_portfolio::CompositePortfolioSolver",
            "active_calls": 4,
            "source": src_h,
            "build_source": src_h,
            **blobs,
        }
        adv_mod.evidence(tpath, adv_mod.native(valid_native))

    # 5-tier historical disposition matrix (strictly distinguishing research/diagnosis vs contract/release)
    tier_matrix = {
        "P10_cartesian_r1_c1": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": False,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "Frozen r=1 c1 min_order=1.7849483343 < 1.9 preserved; diagnosis does not pass c1.",
        },
        "P11_reaction_r1_c7": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": False,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "Frozen r=1 c7 min_order=1.3328 < 1.9 preserved; diagnosis does not pass c7.",
        },
        "P12_sphere_r1_c2": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": False,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "Frozen r=1 c2 Y20 min_order=1.4895 < 1.9 preserved; diagnosis/r=2 does not pass c2.",
        },
        "M30_masks_7315_reconciliation": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": True,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "103 NATIVE_TESTED, 518 TYPE_REJECTED, 6694 UNBOUND, 0 PENDING; UNBOUND remains explicit debt.",
        },
        "M40_generic_g0_dev_rehearsal": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": True,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "Development rehearsal only (original_G0_achieved=false, timing_authority=diagnostic_only, 6/81 pointwise >1.20 on poly1).",
        },
        "Q10_e3_coupled_dae_dispute": {
            "research_completed": True,
            "diagnosis_verified": True,
            "implementation_verified": True,
            "original_contract_passed": False,
            "release_qualified": False,
            "note": "Historical E3 reference cells remain quarantined; coupled-DAE Candidate A regression escalated to H22/H23.",
        },
    }
    for rec in tier_matrix.values():
        verify_five_tier_record(rec)

    neg = run_all_10_negative_controls(wt, rows, expected, adv_mod)

    return {
        "schema": "vigilode.continuation.b01_schema.v1",
        "node": "B01",
        "historical_counts": counts,
        "historical_total": sum(counts.values()),
        "pending_count": counts.get("PENDING", 0),
        "positive_native_interface_verified": True,
        "five_tier_epistemic_matrix": tier_matrix,
        "negative_controls": neg,
        "release_authority": "NONE",
    }


def main() -> None:
    wt = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[4]
    out = run_b01_audit(wt)
    print(json.dumps(out, indent=2, sort_keys=True, ensure_ascii=False))


if __name__ == "__main__":
    main()
