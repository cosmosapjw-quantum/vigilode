#!/usr/bin/env python3
"""Offline self-verifier for research/vigilode_release/20261214_rc_post_h00.

Reuses hardened_verify.py (20261213_rc_dag_exec/harness/hardened_verify.py) to verify:
  - H30 432-row 4-build Williams C8 panel (< 1.20x across n=64, 65, 180; 0/0 direct/steady allocs)
  - Frozen witness bit-identity against 20261213_rc_extent/raw/witness-{64,65,180}.bits.gz
  - H30 mask replay (108 rows: A_stopped=48, B_accurate=48, 0 false success)
  - H30 oracle replay (18 rows matching frozen 20261213_rc_mass_cost reference)
  - Compile provenance (Cargo.toml, Cargo.lock, fixtures/rodas5p_coefficients_snapshot.json)
  - Disjoint phase clocks from nodes/H30/mass_cost.json
  - Exact rational IEEE-754 boundary identities
  - All 20 synthetic negative controls (10 original + 8 audit_parent + 2 S02 provenance/clock)
  - SUMMARY.json and nodes/J10/{adversarial_audit,review,validation}.json governance invariants
"""
from __future__ import annotations

import gzip
import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")


def load_hardened_verify(wt: Path):
    hv_path = wt / "research/vigilode_release/20261213_rc_dag_exec/harness/hardened_verify.py"
    spec = importlib.util.spec_from_file_location("vigilode_hardened_verify", hv_path)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def verify_j10_and_summary(pkt: Path) -> dict[str, Any]:
    summary = json.loads((pkt / "SUMMARY.json").read_text(encoding="utf-8"))
    j10_audit = json.loads((pkt / "nodes/J10/adversarial_audit.json").read_text(encoding="utf-8"))
    j10_review = json.loads((pkt / "nodes/J10/review.json").read_text(encoding="utf-8"))
    j10_val = json.loads((pkt / "nodes/J10/validation.json").read_text(encoding="utf-8"))

    lf = summary["ledger_final"]
    assert lf["records"] == 25, f"expected 25 ledger records, got {lf['records']}"
    assert lf["head"] == "c7d260adac163a242ca4fcbbb3a328f85d332b8bea8a632a5d21bc520a9bdbb5"
    assert lf["stopped"] == "OWNER_REVIEW_OR_NEW_REVISION"
    assert lf["ready_development"] == []
    assert lf["requires_action"] == []
    assert lf["release_authority"] == "NONE_FROM_THIS_TOOL"
    assert lf["closed"] is False

    assert summary["open_major_findings"] == ["MAJOR-J10-01", "MAJOR-J10-02"]
    assert summary["release_posture"] == "0.3.0-exp.2 HOLD"
    assert summary["original_G0_achieved"] is False
    assert summary["oq6_locked"] is True
    assert summary["production_default_changed"] is False
    assert summary["epoch_changed"] is False
    assert summary["timing_authority"] == "diagnostic_only"

    assert j10_review["decision"] == "HALT"
    assert j10_review["severity"] == "MAJOR"
    assert j10_review["open_major_or_blocker"] == 2
    assert j10_review["open_major_ids"] == ["MAJOR-J10-01", "MAJOR-J10-02"]
    assert j10_review["reviewer_actor"] == "antigravity-independent-reviewer-j10-v1"
    assert j10_val["all_passed"] is False
    assert j10_val["checks"]["zero_open_major_or_blocker_code_defects"] is False
    assert j10_val["checks"]["zero_evidence_provenance_defects"] is True
    assert j10_val["checks"]["epoch_v3_120_pins_intact"] is True
    assert j10_val["checks"]["oq6_protected_files_zero"] is True
    assert j10_audit["verdict"]["ledger_decision"] == "HALT"
    assert j10_audit["verdict"]["severity"] == "MAJOR"
    assert j10_audit["verdict"]["counts"]["major"] == 2
    assert j10_audit["verdict"]["counts"]["blocker"] == 0
    assert j10_audit["verdict"]["counts"]["evidence_or_provenance_defects"] == 0

    return {
        "ledger_records": lf["records"],
        "ledger_head": lf["head"],
        "stopped": lf["stopped"],
        "open_major_findings": summary["open_major_findings"],
        "release_posture": summary["release_posture"],
    }


def main() -> None:
    wt = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[3]
    pkt = wt / "research/vigilode_release/20261214_rc_post_h00"
    post_raw = pkt / "raw"
    ext_raw = wt / "research/vigilode_release/20261213_rc_extent/raw"
    mc_raw = wt / "research/vigilode_release/20261213_rc_mass_cost/raw"
    safe_raw = wt / "research/vigilode_release/20261213_rc_safe_mass/raw"

    hv = load_hardened_verify(wt)

    timing_rows = hv.read_jsonl_gz(post_raw / "final-timing.jsonl.gz")
    witness_map = {n: gzip.decompress((post_raw / f"witness-{n}.bits.gz").read_bytes()) for n in hv.SIZES}
    pinned_sha = {n: hv.sha256_bytes(gzip.decompress((ext_raw / f"witness-{n}.bits.gz").read_bytes())) for n in hv.SIZES}
    c8 = hv.validate_c8_panel_hardened(timing_rows, witness_map, pinned_sha, claimed_speed_target=True)
    assert c8["speed_target"] is True

    # Verify C8_SUMMARY.json matches recomputed medians closely
    c8_summary = json.loads((post_raw / "C8_SUMMARY.json").read_text(encoding="utf-8"))
    assert c8_summary["row_count"] == 432
    assert c8_summary["speed_target_met_all_dims"] is True
    for n in hv.SIZES:
        sn = str(n)
        recomputed = c8["per_dim"][sn]["final_over_guard"]["median"]
        recorded = c8_summary["per_dim"][sn]["total_solve_ratio"]["final_over_guard"]["median"]
        assert abs(recomputed - recorded) < 1e-12, f"n={n}: {recomputed} != {recorded}"
        assert recomputed < 1.20, f"n={n}: ratio {recomputed} >= 1.20"

    mask_rows = hv.read_jsonl_gz(post_raw / "final-mask.jsonl.gz")
    mask_counts = hv.validate_mask_rows(mask_rows)
    assert mask_counts == {"A_stopped": 48, "B_accurate": 48}, f"unexpected mask_counts: {mask_counts}"

    oracle_rows = hv.read_jsonl_gz(post_raw / "final-oracle.jsonl.gz")
    oracle_ref_rows = hv.read_jsonl_gz(mc_raw / "final-oracle.jsonl.gz")
    oracle_ref = {(r["family"], r["case"], r.get("n")): hv.canonical(r) for r in oracle_ref_rows}
    oracle_summary = hv.validate_oracle_rows_hardened(oracle_rows, oracle_ref)
    assert oracle_summary["count"] == 18

    h30_mc = json.loads((pkt / "nodes/H30/mass_cost.json").read_text(encoding="utf-8"))
    compile_manifest = {"compile_inputs": h30_mc["compile_provenance"]}
    hv.validate_compile_provenance(compile_manifest, wt)

    phase_clocks = h30_mc["phase_clocks_n64_verified"]
    hv.validate_phase_clocks(phase_clocks)

    adv_ref = hv.read_jsonl_gz(safe_raw / "adversarial-measurement.jsonl.gz")
    neg = hv.run_all_20_negative_controls(
        wt, adv_ref, mask_rows, timing_rows, witness_map, pinned_sha, oracle_rows, oracle_ref, compile_manifest, phase_clocks
    )
    assert neg["total"] == 20 and neg["all_rejected"] is True

    identities = hv.verify_exact_arithmetic_identities()
    governance = verify_j10_and_summary(pkt)

    out = {
        "schema": "vigilode.rc.post_h00.verifier.v1",
        "release": "HOLD",
        "c8_verified": c8,
        "mask_counts": mask_counts,
        "oracle_verified": oracle_summary,
        "compile_provenance": compile_manifest["compile_inputs"],
        "phase_clocks_n64_verified": phase_clocks,
        "exact_identities": identities,
        "negative_controls": {
            "total": neg["total"],
            "original_10_rejected": neg["original_10_rejected"],
            "new_8_rejected": neg["new_8_rejected"],
            "s02_extra_2_rejected": neg["s02_extra_2_rejected"],
            "all_rejected": neg["all_rejected"],
        },
        "governance": governance,
    }
    print(json.dumps(out, indent=2, sort_keys=True, ensure_ascii=False))


if __name__ == "__main__":
    main()
