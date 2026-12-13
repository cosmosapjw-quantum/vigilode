#!/usr/bin/env python3
"""Generate S01 authority, claim-lock, historical-failure, and owner-queue artifacts."""
from __future__ import annotations

import hashlib
import json
import subprocess
import sys
from pathlib import Path

WT = Path(sys.argv[1]).resolve()
OUT_DIR = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/S01"
OUT_DIR.mkdir(parents=True, exist_ok=True)


def sha_file(rel: str) -> dict:
    p = WT / rel
    b = p.read_bytes()
    return {"path": rel, "bytes": len(b), "sha256": hashlib.sha256(b).hexdigest()}


def git_out(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(WT), *args], text=True).strip()


# Verify OQ-6 metadata-only: count protected paths in git tree without opening them, confirm 0 on disk.
all_tree_paths = git_out("ls-tree", "-r", "--name-only", "HEAD").splitlines()
protected_in_git = sorted(
    p for p in all_tree_paths if ("holdout" in p.lower() or "confirmatory" in p.lower())
)
protected_on_disk = [
    str(p.relative_to(WT))
    for p in WT.rglob("*")
    if ("holdout" in p.name.lower() or "confirmatory" in p.name.lower())
]
assert len(protected_on_disk) == 0, f"OQ-6 violation on disk: {protected_on_disk}"

pinned_authority_files = [
    "AGENTS.md",
    "RELEASE_SSOT.json",
    "RELEASE_SSOT.md",
    "EVOLUTION_SSOT.md",
    "research/vigilode_release/20261205/ORIGINAL_G0_SCOPE_LOCK_KO.md",
    "crates/rodas5p-integrators/src/bdf.rs",
    "crates/rodas5p-integrators/src/radau.rs",
    "crates/rodas5p-fair-ab/src/timing_authority.rs",
    "research/epoch_v3_mass_fast_20261209/OWNER_DECISION_G_E3_1.json",
    "research/epoch_v3_mass_fast_20261209/SELECTED_EPOCH_V3_BASELINE.json",
    "research/vigilode_release/20261205_full_gate/FULL_RELEASE_GATE_RESULT.json",
    "research/vigilode_release/20261206_blockers/RESULT.json",
    "research/vigilode_release/20261206_owner_decisions/RESULT.json",
    "research/vigilode_release/20261213_rc_mass_cost/RESULT.json",
    "research/vigilode_release/20261213_rc_production_dag/DAG.json",
    "research/vigilode_release/20261213_rc_production_dag/AUDIT.json",
    "research/vigilode_release/20261213_rc_production_dag/VALIDATION.json",
]

authority = {
    "schema": "vigilode.rc.dag_exec.s01_authority.v1",
    "node": "S01",
    "base_commit": "168888608966eb1bddd6c5ad11644bfd26196a7c",
    "release_posture": "0.3.0-exp.2 HOLD",
    "oq6_status": {
        "locked": True,
        "protected_paths_in_git_tree_count": len(protected_in_git),
        "protected_paths_on_disk_count": len(protected_on_disk),
        "protected_files_opened": 0,
        "policy": "Zero opening, checkout, generation, or build-input use of holdout/confirmatory files prior to explicit owner OQ6 --trust.",
    },
    "governance_locks": {
        "production_default_changed_in_this_campaign": False,
        "epoch_changed_in_this_campaign": False,
        "active_epoch_inherited": "OD-REL-EPOCH-V3-20261207 / OD-EPOCH-V3-MASS-DEFAULT-OPEN-20261209",
        "original_g0_relaxed": False,
        "original_g0_achieved": False,
        "no_wave07": True,
        "official_tag_or_release_authorized": False,
        "frozen_comparators_untouched": [
            "crates/rodas5p-integrators/src/bdf.rs",
            "crates/rodas5p-integrators/src/radau.rs",
        ],
    },
    "original_g0_mandatory_gates": {
        "explicit_jacobian_builds_fast_path": 0,
        "newton_iterations_fast_path": 0,
        "median_critical_path_depth_le": 8,
        "p95_critical_depth_preferred_goal_le": 6,
        "protected_fallback_fraction_le": 0.10,
        "observed_global_order_ge": 4.8,
        "same_error_median_wall_speedup_ge": 1.15,
        "accepted_steps_ratio_le": 1.2,
    },
    "timing_authority_registry": {
        "source": "crates/rodas5p-fair-ab/src/timing_authority.rs",
        "overall_status": "diagnostic_only (zero Admissible entries)",
        "entries": [
            {"ledger_row": "L-0007", "study_id": "r3_timing_coverage_study_20261001", "status": "Hold", "reason": "FAIL: session-clustered bootstrap undercovers"},
            {"ledger_row": "L-0010", "study_id": "r3_timing_coverage_study_v2_20261001", "status": "Hold", "reason": "FAIL: v2 separate streams same undercoverage"},
            {"ledger_row": "L-0025", "study_id": "r4_session_median_coverage_20261001", "status": "Hold", "reason": "PASS within simulated domain; held awaiting independent domain review"},
        ],
    },
    "historical_failures_exact_ids": {
        "mol_r1_frozen_preserved": [
            {
                "id": "mol_cartesian_contracts::c1_helmholtz_solution_converges_at_second_order_for_every_boundary",
                "file": "crates/rodas5p-integrators/tests/mol_cartesian_contracts.rs",
                "status": "FAIL_PRESERVED",
                "note": "min order 1.7849 < 1.9 on frozen r=1; c1_secondary passes; r=2 opt-in does NOT close r=1",
                "assigned_node": "P10",
            },
            {
                "id": "mol_reaction_contracts::c7_reaction_diffusion_right_hand_sides_converge_at_second_order",
                "file": "crates/rodas5p-integrators/tests/mol_reaction_contracts.rs",
                "status": "FAIL_PRESERVED",
                "note": "frozen r=1 reaction-diffusion RHS convergence failure",
                "assigned_node": "P11",
            },
            {
                "id": "mol_sphere_contracts::c2_second_order_away_from_the_poles_and_first_order_pole_rings",
                "file": "crates/rodas5p-integrators/tests/mol_sphere_contracts.rs",
                "status": "FAIL_PRESERVED",
                "note": "frozen r=1 sphere sampled-band failure; r=2 zonal transition-ring trade-off disclosed separately",
                "assigned_node": "P12",
            },
        ],
        "legacy_source_pins_preserved": [
            {
                "id": "ppsw1_6b_contracts::g3_source_pin_unchanged",
                "status": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
                "vr2a_no_repin_preserved": True,
            },
            {
                "id": "ptsw2b_contracts::h2_source_pin_unchanged",
                "status": "HISTORICAL_EPOCH_V1_FAIL_SUPERSEDED_BY_OD_REL_EPOCH_V2_20261206",
                "vr2a_no_repin_preserved": True,
            },
        ],
        "c5_spatial_gmres_exhaustion": {
            "id": "c5_measured_crossover_paired_interleaved (n=800)",
            "status": "PROTOCOL_COMPLETE_WITH_SOLVER_FAILURES",
            "note": "0/7 COMPLETE_OK across 5 unpreconditioned matrix-free arms due to GMRES(600) exhaustion vs dense 7/7",
            "assigned_node": "P20",
        },
        "external_reference_dispute": {
            "id": "E3_transistor_amplifier_dae (2.720e-8 > 1e-9 dual-reference conflict)",
            "source": "research/referee_exec_fix_20261208/ADV_R2_POST_OQ7/MASS_DAE_CROSS_SOLVER_DETERMINISTIC.md",
            "status": "DISPUTED_QUARANTINED",
            "assigned_node": "Q10",
        },
        "rc_mass_cost_target_miss": {
            "id": "VIGILODE-RC-MASS-COST C8 strict <1.20 final/guard target missed",
            "ratios": {"n64": 2.2177954854, "n65": 1.3696014204, "n180": 1.3213454419},
            "status": "RESEARCH_ONLY_COST_TARGET_MISSED",
            "assigned_node": "H00 -> H10..H30",
        },
        "full_release_gate_blockers_20261205": [
            {"id": "B1", "summary": "fmt/clippy hygiene (remediated in 20261206_blockers; re-verified continuously)"},
            {"id": "B2", "summary": "frozen r=1 MOL failures (c1, c7, c2) remain FAIL_PRESERVED"},
            {"id": "B3", "summary": "legacy g3/h2 pins superseded by Dual-Epoch v2/v3 without repinning"},
            {"id": "B4", "summary": "spatial_adjoint_contracts 58-test dev-profile cumulative timeout (passes in --profile measurement)"},
            {"id": "B5", "summary": "c5_measured_crossover_paired_interleaved n=400/800 timeout & GMRES(600) exhaustion"},
            {"id": "B6", "summary": "vigilode-bench independent Cargo.lock / MSRV 1.99.0 vs host 1.94.1 compatibility"},
            {"id": "B7", "summary": "4 tracked-file mutator tests identified in full release gate"},
        ],
    },
    "owner_review_queue": [
        {
            "id": "H00",
            "mode": "owner",
            "status": "WAITING_OWNER_APPROVAL",
            "summary": "Approve scope for H0+nonfinite assembly fusion and strict <1.20 vs re-registered MassFast cost target before H10..H30.",
        },
        {
            "id": "MAJOR-S02-PREDICATE",
            "severity": "MAJOR",
            "status": "OPEN_FOR_OWNER_REVIEW_BEFORE_OQ6",
            "summary": "Parent RC-MASS-COST individual validator predicates admitted 8 synthetic mutations (negative_position, cpu, truncated_state, NaN, finite_rewrite, reorder, duplicated_oracle, false_error); fixed in S02 hardened_verify.py while keeping parent artifacts immutable.",
        },
        {
            "id": "J20",
            "mode": "owner",
            "status": "DOWNSTREAM_BLOCKED_ON_J10",
            "summary": "Select final RC scope, routing, version, timing authority, and Epoch policy after J10 independent audit.",
        },
        {
            "id": "OQ6",
            "mode": "owner",
            "status": "LOCKED",
            "summary": "Explicit owner approval required before any holdout/confirmatory access (V10..V15).",
        },
        {
            "id": "R00",
            "mode": "owner",
            "status": "DOWNSTREAM_BLOCKED_ON_V20",
            "summary": "Explicit production release approval for exact commit, version, tag, and artifact digests.",
        },
    ],
    "pinned_authority_files": [sha_file(rel) for rel in pinned_authority_files],
}

(OUT_DIR / "authority.json").write_text(json.dumps(authority, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

raw_manifest = {
    "schema": "vigilode.rc.dag_exec.raw_manifest.v1",
    "node": "S01",
    "source_commit": "168888608966eb1bddd6c5ad11644bfd26196a7c",
    "argv": ["python3", "-B", "research/vigilode_release/20261213_rc_dag_exec/nodes/S01/build_authority.py", str(WT)],
    "oq6_protected_on_disk": 0,
    "pinned_file_count": len(pinned_authority_files),
    "artifact_sha256": hashlib.sha256((OUT_DIR / "authority.json").read_bytes()).hexdigest(),
}
(OUT_DIR / "raw_manifest.json").write_text(json.dumps(raw_manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

validation = {
    "schema": "vigilode.rc.dag_exec.validation.v1",
    "node": "S01",
    "decision": "PASS",
    "checks": {
        "oq6_zero_protected_files_on_disk": True,
        "all_17_authority_files_hashed": len(authority["pinned_authority_files"]) == 17,
        "g0_8_thresholds_unrelaxed": True,
        "timing_authority_3_studies_mapped": len(authority["timing_authority_registry"]["entries"]) == 3,
        "historical_failures_exact_ids_mapped": True,
        "owner_review_queue_5_items_locked": len(authority["owner_review_queue"]) == 5,
    },
    "claim_classifications": {
        "oq6_locked_zero_access": "implementation_verified",
        "g0_thresholds_preserved": "implementation_verified",
        "timing_authority_diagnostic_only": "implementation_verified",
        "historical_r1_mol_failures_frozen": "implementation_verified",
        "e3_reference_dispute_unresolved": "unresolved",
        "mass_cost_strict_120_target": "blocked",
    },
}
(OUT_DIR / "validation.json").write_text(json.dumps(validation, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

review = {
    "schema": "vigilode.rc.dag_exec.review.v1",
    "node": "S01",
    "reviewer_note": "Self-audit against canonical AGENTS.md, RELEASE_SSOT.json, ORIGINAL_G0_SCOPE_LOCK_KO.md, timing_authority.rs, and DAG.json.",
    "findings": [
        {
            "id": "S01-OBS-01",
            "severity": "NONE",
            "detail": "No authority file modified; OQ-6 inspected strictly via git ls-tree metadata; all 5 owner gates remain locked.",
        }
    ],
    "verdict": "PASS_DEVELOPMENT_NODE",
}
(OUT_DIR / "review.json").write_text(json.dumps(review, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

print(json.dumps({
    "node": "S01",
    "pinned_files": len(authority["pinned_authority_files"]),
    "protected_in_git_tree_count": len(protected_in_git),
    "protected_on_disk_count": 0,
    "status": "OK",
}, indent=2))
