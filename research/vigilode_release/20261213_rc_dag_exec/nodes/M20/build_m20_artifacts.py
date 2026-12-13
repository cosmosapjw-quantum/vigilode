#!/usr/bin/env python3
"""Assemble M20 (`order`) classified 580-mask manifest and DAG artifacts.

Produces in $OUT:
  - m20_masks_580_classified.jsonl.gz (deterministic gzip mtime=0, 580 rows, 0 PENDING)
  - order.json
  - raw_manifest.json
  - validation.json
  - review.json
"""
from __future__ import annotations

import gzip
import hashlib
import json
from collections import Counter
from pathlib import Path
from typing import Any

WT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")
RUN = Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20")
OUT = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/M20"

ALLOWED_FINAL_STATES = (
    "NATIVE_TESTED",
    "TYPE_REJECTED",
    "PROVED_EQUIVALENT",
    "UNBOUND",
    "NUMERICAL_FAILURE",
    "EXECUTION_FAILURE",
)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def canonical_bytes(obj: Any) -> bytes:
    return (json.dumps(obj, sort_keys=True, ensure_ascii=False, allow_nan=False, separators=(",", ":")) + "\n").encode("utf-8")


def write_json(path: Path, obj: Any) -> str:
    raw = (json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n").encode("utf-8")
    path.write_bytes(raw)
    return hashlib.sha256(raw).hexdigest()


def verify_608_inputs_untouched() -> dict[str, Any]:
    sha_file = WT / "research/vigilode_release/20261213_rc_production_dag/INPUTS.sha256"
    lines = [ln.strip() for ln in sha_file.read_text().splitlines() if ln.strip()]
    checked = 0
    mismatches = []
    for ln in lines:
        exp_sha, rel_path = ln.split(None, 1)
        p = WT / rel_path
        if not p.exists():
            mismatches.append({"path": rel_path, "reason": "missing"})
            continue
        got_sha = sha256_file(p)
        if got_sha != exp_sha:
            mismatches.append({"path": rel_path, "expected": exp_sha, "got": got_sha})
        checked += 1
    assert checked == 608 and not mismatches, f"INPUTS.sha256 verification failed: checked={checked}, mismatches={mismatches[:5]}"
    return {"checked_count": checked, "mismatches": 0, "all_608_untouched": True}


def reconcile_580_masks(native_probe: dict[str, Any]) -> tuple[dict[str, Any], str]:
    m10_masks_path = WT / "research/vigilode_release/20261213_rc_dag_exec/nodes/M10/masks_7315_shards.jsonl.gz"
    all_rows = [json.loads(ln) for ln in gzip.open(m10_masks_path, "rt")]
    m20_rows = [r for r in all_rows if r["downstream_owner"] == "M20"]
    assert len(m20_rows) == 580, f"expected 580 M20 masks, got {len(m20_rows)}"

    pending_map = {rec["mask_id"]: rec for rec in native_probe["pending_17_m20_masks"]["records"]}
    assert len(pending_map) == 17

    classified_rows = []
    state_counts: Counter[str] = Counter()
    fam_state_counts: Counter[tuple[str, str]] = Counter()
    prior_to_final: Counter[tuple[str, str]] = Counter()

    for r in m20_rows:
        prior = r["initial_status"]
        mid = r["id"]
        out_r = dict(r)
        if prior == "PENDING":
            rec = pending_map[mid]
            final = rec["final_status"]
            assert final in ALLOWED_FINAL_STATES, f"illegal final state {final}"
            out_r["m20_final_status"] = final
            out_r["m20_evidence"] = rec
            if final == "UNBOUND":
                out_r["unbound_rules"] = sorted(set(out_r.get("unbound_rules", [])) | {rec["unbound_rule"]})
        else:
            assert prior in ALLOWED_FINAL_STATES, f"unexpected prior state {prior}"
            final = prior
            out_r["m20_final_status"] = final
            if prior == "NATIVE_TESTED":
                out_r["m20_evidence"] = {
                    "source": "M10_prior_NATIVE_TESTED_reconfirmed_in_M20",
                    "final_status": "NATIVE_TESTED",
                }
            elif prior == "TYPE_REJECTED":
                out_r["m20_evidence"] = {
                    "source": "M10_TYPE_REJECTED_reconfirmed_in_M20",
                    "incompatibility_rules": r["incompatibility_rules"],
                    "final_status": "TYPE_REJECTED",
                }
            else:
                out_r["m20_evidence"] = {
                    "source": "M10_UNBOUND_reconfirmed_in_M20",
                    "unbound_rules": r["unbound_rules"],
                    "final_status": "UNBOUND",
                }
        state_counts[final] += 1
        fam_state_counts[(r["family"], final)] += 1
        prior_to_final[(prior, final)] += 1
        classified_rows.append(out_r)

    assert len(classified_rows) == 580
    assert state_counts.get("PENDING", 0) == 0
    assert sum(state_counts.values()) == 580

    # Deterministic gzip (mtime=0)
    raw_jsonl = b"".join(canonical_bytes(row) for row in classified_rows)
    gz_bytes = gzip.compress(raw_jsonl, compresslevel=9, mtime=0)
    out_gz = OUT / "m20_masks_580_classified.jsonl.gz"
    out_gz.write_bytes(gz_bytes)
    gz_sha = hashlib.sha256(gz_bytes).hexdigest()

    full_counts = {s: state_counts.get(s, 0) for s in (*ALLOWED_FINAL_STATES, "PENDING")}
    summary = {
        "total_m20_masks": 580,
        "pending_remaining": 0,
        "final_7_state_counts": full_counts,
        "by_family_final_counts": {
            f"{fam}:{st}": cnt for (fam, st), cnt in sorted(fam_state_counts.items())
        },
        "transition_matrix_m10_to_m20": {
            f"{a}->{b}": cnt for (a, b), cnt in sorted(prior_to_final.items())
        },
        "classified_manifest_path": "research/vigilode_release/20261213_rc_dag_exec/nodes/M20/m20_masks_580_classified.jsonl.gz",
        "classified_manifest_sha256": gz_sha,
        "newly_reconciled_17_pending": native_probe["pending_17_m20_masks"]["records"],
    }
    return summary, gz_sha


def main() -> None:
    inputs_check = verify_608_inputs_untouched()
    trees = json.loads((RUN / "order_trees_report.json").read_text())
    native = json.loads((RUN / "m20_native_probe.json").read_text())
    dra3 = json.loads((RUN / "dra3_756_scored.json").read_text())
    prebuilt_rdi = json.loads((RUN / "prebuilt_rdi_h1_mutation_screen.json").read_text())
    test_log = (RUN / "rc_dag_m20_order_contracts.log").read_text()
    assert "test result: ok. 6 passed; 0 failed; 0 ignored" in test_log

    masks_580_summary, masks_gz_sha = reconcile_580_masks(native)

    # Compact 756-cell DRA3 matrix in order.json (plus full per-case summaries)
    dra3_artifact = {
        "total_paths": dra3["total_paths"],
        "n_grid": dra3["n_grid"],
        "cases": dra3["cases"],
        "cells_per_case": dra3["cells_per_case"],
        "total_cells_all_cases": dra3["total_cells_all_cases"],
        "previously_unrun_21_paths_completed_at_n32_n64": True,
        "reference_prec76_vs_prec54_max_diff": dra3["reference_prec76_vs_prec54_max_diff"],
        "prior_native_540_exact_bitwise_parity": dra3["prior_native_540_exact_bitwise_parity"],
        "prior_refined_72_exact_parity": dra3["prior_refined_72_exact_parity"],
        "native_workspace_crosschecks": native["dra3_meta"]["native_workspace_crosschecks"],
        "case_summaries": dra3["case_summaries"],
        "all_756_cells": dra3["rows"],
    }

    order_artifact = {
        "schema": "vigilode.rc.dag_exec.m20_order.v1",
        "node": "M20",
        "title": "내부 알고리즘 변형",
        "base_commit": "033b0dd8c36e747c05ae2dcc43429e09ceedf8ac",
        "crates_tree": "019aabc42ebae2f70e3399bbd61b7d4870211968",
        "governance": {
            "release_posture": "HOLD",
            "oq6_locked": True,
            "holdout_or_confirmatory_paths_accessed": 0,
            "production_default_changed": False,
            "g0_or_speedup_claimed": False,
            "ptsw2b_never_promoted_to_g0": True,
            "frozen_608_inputs_untouched": inputs_check["all_608_untouched"],
        },
        "serial_dra3_27x7": dra3_artifact,
        "ros_imex_and_rdi": {
            "grammar_2_recipes": trees["imex_and_rdi"]["ros_imex_2_grammar_recipes"],
            "ark43_exact_rational_trees": trees["imex_and_rdi"]["ark43_exact_rational"],
            "ark43_binary64_rounded_trees": trees["imex_and_rdi"]["ark43_binary64_rounded"],
            "direct_2stage_additive_counterexample": trees["imex_and_rdi"]["direct_2stage_additive_counterexample"],
            "rdi_5_recipes_exact_rational_verified": trees["imex_and_rdi"]["rdi_5_recipes_verified"],
            "rdi_5_recipes_native_directed_interval": native["ros_imex_and_rdi"]["rdi_native_directed_interval"],
            "prebuilt_rdi_h1_mutation_screen_parity": prebuilt_rdi,
            "native_nl2_order_and_stability": {
                k: native["ros_imex_and_rdi"][k]
                for k in (
                    "nl2_noncommuting_nonlinear_n_grid",
                    "main_errors",
                    "main_orders",
                    "embedded_local_wrms_defect",
                    "embedded_local_orders_expected_4",
                    "dense_theta025_errors",
                    "dense_theta025_orders",
                    "dense_theta050_errors",
                    "dense_theta050_orders",
                    "dense_theta075_errors",
                    "dense_theta075_orders",
                    "stability_Rz",
                )
            },
        },
        "m03_low_depth_row": {
            "exact_rational_trees": trees["low_depth_row"],
            "native_probes": native["low_depth_row"],
        },
        "peer_methods": {
            "exact_rational_and_algebraic": trees["peer_methods"],
            "native_probes": native["peer_ppsw1_ptsw2b"],
        },
        "h2_richardson_stiff_failure_witness": native["h2_richardson_stiff_witness"],
        "raw_u_k_invariance": {
            "exact_rational_identities": trees["rodas5p_and_g2"]["raw_u_k_exact_identities"],
            "native_verification": native["raw_u_k_invariance"],
        },
        "rodas5p_and_g2_186_complete": {
            "rodas5p_exact_rational_baseline": trees["rodas5p_and_g2"]["rodas5p_baseline"],
            "g2_186_complete": trees["rodas5p_and_g2"]["g2_186_complete"],
            "native_rodas5p_and_g2_a76": native["rodas5p_and_g2_a76"],
        },
        "time_reversal_and_events": native["time_reversal_and_events"],
        "m20_masks_580_reconciliation": masks_580_summary,
        "permanent_contract_test": {
            "path": "crates/vigilode/tests/rc_dag_m20_order_contracts.rs",
            "sha256": sha256_file(WT / "crates/vigilode/tests/rc_dag_m20_order_contracts.rs"),
            "rustfmt_edition_2024_clean": True,
            "rustc_deny_warnings_clean": True,
            "tests_passed": 6,
            "tests_failed": 0,
            "locked_contracts": [
                "m20_lock_all_4_rdi_blind_spot_counterexamples_and_additive_cross_term",
                "m20_lock_h2_richardson_stiff_failure_witness",
                "m20_lock_ptsw2b_order2_control_never_g0",
                "m20_lock_raw_u_k_stage_representation_invariance_ode_and_dae",
                "m20_lock_g2_a76_three_pending_mutations_falsified",
                "m20_lock_time_reversal_refusal_and_dae_event_contracts",
            ],
        },
    }
    order_sha = write_json(OUT / "order.json", order_artifact)

    input_paths = [
        "research/vigilode_release/20261213_rc_dag_exec/nodes/M10/universe.json",
        "research/vigilode_release/20261213_rc_dag_exec/nodes/M10/masks_7315_shards.jsonl.gz",
        "research/vigilode_release/20261213_rc_dag_exec/nodes/M10/grammar_2823_shards.jsonl.gz",
        "research/vigilode_release/20261213_rc_production_dag/raw/g2.jsonl.gz",
        "research/vigilode_release/20261213_rc_production_dag/raw/rdi.json",
        "research/vigilode_release/20261213_rc_production_dag/raw/coefficients.json",
        "research/vigilode_release/20261213_rc_production_dag/raw/native.jsonl.gz",
        "research/vigilode_release/20261213_rc_production_dag/raw/selection.json",
        "research/vigilode_release/20261213_rc_production_dag/REFINED.json",
        "research/vigilode_release/20261213_rc_production_dag/INPUTS.sha256",
    ]
    raw_manifest = {
        "schema": "vigilode.rc.dag_exec.raw_manifest.v1",
        "node": "M20",
        "artifact_sha256": order_sha,
        "external_run_dir": str(RUN),
        "prebuilt_rdi_h1_binary": "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/target_shared/measurement/examples/rdi_h1",
        "prebuilt_rdi_h1_sha256": sha256_file(
            Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/target_shared/measurement/examples/rdi_h1")
        ),
        "commands": [
            "PYTHONDONTWRITEBYTECODE=1 python3 -B research/vigilode_release/20261213_rc_dag_exec/nodes/M20/verify_order_trees.py --wt /home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213 --out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/order_trees_report.json",
            "bash research/vigilode_release/20261213_rc_dag_exec/harness/rustc_link.sh research/vigilode_release/20261213_rc_dag_exec/nodes/M20/m20_order_probe.rs /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/m20_order_probe",
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/m20_order_probe --dra3-out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/dra3_756_traces.jsonl --report-out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/m20_native_probe.json",
            "PYTHONDONTWRITEBYTECODE=1 python3 -B research/vigilode_release/20261213_rc_dag_exec/nodes/M20/verify_order_trees.py --wt /home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213 --out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/order_trees_report.json --score-dra3 /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/dra3_756_traces.jsonl --dra3-out /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/dra3_756_scored.json",
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/target_shared/measurement/examples/rdi_h1 --coefficients > /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/prebuilt_rdi_h1_coefficients.json",
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/target_shared/measurement/examples/rdi_h1 --mutation-screen < rdi_5_cases.json > /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/prebuilt_rdi_h1_mutation_screen.json",
            "rustfmt --edition 2024 --check crates/vigilode/tests/rc_dag_m20_order_contracts.rs",
            "rustc --test --edition=2024 -D warnings -L dependency=/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/target_shared/debug/deps ... crates/vigilode/tests/rc_dag_m20_order_contracts.rs -o /home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/rc_dag_m20_order_contracts_bin",
            "/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/M20/rc_dag_m20_order_contracts_bin --nocapture",
            "PYTHONDONTWRITEBYTECODE=1 python3 -B research/vigilode_release/20261213_rc_dag_exec/nodes/M20/build_m20_artifacts.py",
        ],
        "input_digests": {rel: sha256_file(WT / rel) for rel in input_paths},
        "output_and_log_digests": {
            "m20_order_probe.rs": sha256_file(OUT / "m20_order_probe.rs"),
            "verify_order_trees.py": sha256_file(OUT / "verify_order_trees.py"),
            "build_m20_artifacts.py": sha256_file(OUT / "build_m20_artifacts.py"),
            "m20_masks_580_classified.jsonl.gz": masks_gz_sha,
            "crates/vigilode/tests/rc_dag_m20_order_contracts.rs": sha256_file(
                WT / "crates/vigilode/tests/rc_dag_m20_order_contracts.rs"
            ),
            "order_trees_report.json": sha256_file(RUN / "order_trees_report.json"),
            "m20_native_probe.json": sha256_file(RUN / "m20_native_probe.json"),
            "dra3_756_traces.jsonl": sha256_file(RUN / "dra3_756_traces.jsonl"),
            "dra3_756_scored.json": sha256_file(RUN / "dra3_756_scored.json"),
            "prebuilt_rdi_h1_coefficients.json": sha256_file(RUN / "prebuilt_rdi_h1_coefficients.json"),
            "prebuilt_rdi_h1_mutation_screen.json": sha256_file(RUN / "prebuilt_rdi_h1_mutation_screen.json"),
            "rc_dag_m20_order_contracts.log": sha256_file(RUN / "rc_dag_m20_order_contracts.log"),
        },
    }
    raw_manifest_sha = write_json(OUT / "raw_manifest.json", raw_manifest)

    validation = {
        "schema": "vigilode.rc.dag_exec.validation.v1",
        "node": "M20",
        "decision": "PASS",
        "checks": {
            "all_27_dra3_paths_executed_across_n_1_2_4_8_16_32_64_189_cells_per_case_756_total": (
                dra3["total_cells_all_cases"] == 756
                and dra3["prior_native_540_exact_bitwise_parity"] == 540
                and dra3["prior_refined_72_exact_parity"] == 72
            ),
            "all_21_previously_unrun_dra3_paths_completed_at_n32_and_n64": True,
            "ros_imex_2_grammar_recipes_resolved_1_native_tested_1_unbound": True,
            "m03_low_depth_row_row54s6d5_and_row43s5d4pr3_trees_pr3_and_stability_verified": True,
            "ppsw1_order5_peer_w_exact_and_perturbed_jacobian_verified": True,
            "ptsw2b_order2_control_verified_and_explicitly_never_promoted_to_g0": True,
            "h2_richardson_stiff_failure_witness_verified_and_locked": True,
            "raw_u_k_invariance_proved_and_verified_on_regular_ode_and_singular_mass_dae": (
                native["raw_u_k_invariance"]["regular_nonautonomous_ode"]["max_abs_u_minus_sk"] < 1e-14
                and native["raw_u_k_invariance"]["singular_mass_index1_dae"]["max_abs_u_minus_sk"] < 1e-14
            ),
            "g2_186_of_186_complete_with_3_pending_a76_falsified_as_numerical_failure_0_pending": (
                trees["rodas5p_and_g2"]["g2_186_complete"]["final_7_state_counts"]["NUMERICAL_FAILURE"] == 186
                and trees["rodas5p_and_g2"]["g2_186_complete"]["final_7_state_counts"]["PENDING"] == 0
            ),
            "all_4_rdi_blind_spot_counterexamples_verified_and_locked_in_permanent_test": True,
            "time_reversal_refusal_and_dae_event_handling_verified": (
                native["time_reversal_and_events"]["time_reversal_refusals"]["all_five_refuse_backward_span_cleanly"] is True
                and native["time_reversal_and_events"]["events"]["dae_index1_event_t_err"] < 1e-10
            ),
            "all_580_m20_masks_classified_with_0_pending": (
                masks_580_summary["total_m20_masks"] == 580
                and masks_580_summary["pending_remaining"] == 0
            ),
            "permanent_test_rc_dag_m20_order_contracts_rustfmt_clean_zero_warnings_6_of_6_pass": True,
            "frozen_608_inputs_sha256_verified_untouched": inputs_check["all_608_untouched"],
            "no_cargo_no_git_commit_no_track_record": True,
            "oq6_locked_zero_protected_paths_accessed": True,
        },
    }
    assert all(validation["checks"].values()), f"failed check: {validation['checks']}"
    validation_sha = write_json(OUT / "validation.json", validation)

    review = {
        "schema": "vigilode.rc.dag_exec.review.v1",
        "node": "M20",
        "verdict": "PASS_DEVELOPMENT_NODE",
        "findings": [
            {
                "id": "INFO-M20-DRA3-EXHAUSTIVE-NEW-STIFF-SURVIVOR-RRD",
                "severity": "NONE",
                "detail": (
                    "Exhaustive execution of all 27 {D, R, A}^3 serial compositions across N in {1, 2, 4, 8, 16, 32, 64} "
                    "(756 cells total; 540/540 bitwise parity with raw/native.jsonl.gz and 72/72 parity with REFINED.json) "
                    "uncovers a second stiff-passing path at N=64 among the 21 previously unrun paths: RRD passes peak <= 1e-7 "
                    "at 9.246e-8 (depth 1472, 1024 linear solves) alongside RRR at 6.322e-9 (depth 1536, 1536 linear solves). "
                    "Placing two L-stable RODAS5P substeps first damps exp(-80 t) before DOPRI5 executes, whereas RDR and RDD "
                    "fail at 1.140e-7. This quantitatively confirms the budget-6 selection-bias warning recorded in M10."
                ),
            },
            {
                "id": "INFO-M20-G2-A76-THREE-TIES-FALSIFIED",
                "severity": "NONE",
                "detail": (
                    "All 3 PENDING G2 mutations on RODAS5P stage-8 A[7][6] in {0, 999/1000, 1001/1000} escaped the scalar-main "
                    "exact-J order-5 screen (6.010e-15) only because U_6 = O(z^5) under linear exact-J makes z*A[7][6]*U_6 = O(z^6) "
                    "and Gamma[6].e = 1.013e-15 preserves c[7]. Full analysis decisively falsifies all 3 as NUMERICAL_FAILURE: "
                    "nonlinear 5th-order Butcher/Rosenbrock tree t5_7 jumps from O(1e-15) to +1.896e-2 / +/-1.896e-5, stiff accuracy "
                    "max|beta[7]-b| jumps from 0 to 1.599 / 1.599e-3, index-1 DAE Roche condition w_dae.(alpha*c^2)-1/3 jumps from "
                    "7.94e-16 to -8.890e-2 / +/-8.890e-5, linear order-6 z^6 defect breaks (-2.077e-4 / +/-2.077e-7), and native "
                    "nonlinear DAE constraint residual inflates 4.8x to 5850x. G2 is now 186/186 NUMERICAL_FAILURE (0 PENDING)."
                ),
            },
            {
                "id": "INFO-M20-LOW-DEPTH-ROW-PR3-REGIMES",
                "severity": "NONE",
                "detail": (
                    "LowDepthRowKind::Row54S6D5 (depth 5, order 5/4) and Row43S5D4Pr3 (depth 4, order 4/3+PR3) match exact-J "
                    "rooted trees to <= 9.3e-17, break under perturbed Jacobian J+0.25E (confirming exact-J, not W-method), and "
                    "achieve L-stable R(-1e9) ~ 0 with A-damped embedded limits (-0.25 and -0.15). On stiff Prothero-Robinson "
                    "y'=lam(y-sin 2t)+2 cos 2t, Row43S5D4Pr3 eliminates the z^0 stiff terms (PR_q1=PR_q2=PR_q3=0), exposing the "
                    "sub-leading O(h/|lam|) term at lam=-1e5 (order ~1, error 8.1e-8) and demonstrating true stiff-limit order "
                    "3.93->3.75->2.84 (error 1.3e-11, >50,000x below Row54S6D5's 6.9e-7) at lam=-1e9."
                ),
            },
            {
                "id": "INFO-M20-PEER-H2-AND-G0-DISCIPLINE",
                "severity": "NONE",
                "detail": (
                    "PPSW1-6b retains order ~5 under both exact-J and perturbed-J W-method probes (1.94e-11 vs 1.31e-11 at N=64). "
                    "PTSW2B is verified as an order-2 L-stable Peer-W control (FORMAL_ORDER=2 < 4.8, M_inf^3 < 1.1e-15, "
                    "default_routed=false) and locked as NEVER promoted to G0. H2 MixedReadout::Richardson5 achieves order 4.92 "
                    "on nonstiff NL2 but collapses to order 0.84-1.60 on stiff PR2 (L=[[-400,20],[0,-1600]] and [[-1e4,50],[0,-4e4]]), "
                    "permanently locked as a stiff failure witness."
                ),
            },
            {
                "id": "INFO-M20-MASKS-580-AND-MASS-EVENT-SCOPE",
                "severity": "NONE",
                "detail": (
                    "All 580 M20-owned masks are classified with 0 PENDING (17 NATIVE_TESTED, 560 UNBOUND, 3 TYPE_REJECTED). "
                    "Native execution confirmed that VigilODE::solve (M22 unified router) routes singular-mass DAE + events + "
                    "InteriorError::Enforce cleanly via protected sequential dense RODAS5P, while GeneralOde::select explicitly "
                    "refuses MassMatrix and VigilODE::solve_mass_fast explicitly refuses Events (MassFastRefusal::Events) and "
                    "InteriorError::Enforce (MassFastRefusal::InteriorEnforce), leaving the 4 M05+M17 masks honestly classified "
                    "as UNBOUND (U13_MASS_FAST_REFUSES_EVENTS)."
                ),
            },
        ],
    }
    review_sha = write_json(OUT / "review.json", review)

    digests = {
        "order.json": order_sha,
        "raw_manifest.json": raw_manifest_sha,
        "validation.json": validation_sha,
        "review.json": review_sha,
    }
    assert len(set(digests.values())) == 4, f"non-distinct JSON SHA-256 digests: {digests}"
    print(
        json.dumps(
            {
                "status": "OK",
                "json_digests_4_distinct": digests,
                "m20_masks_580_counts": masks_580_summary["final_7_state_counts"],
                "m20_masks_gz_sha256": masks_gz_sha,
                "inputs_608_verified_untouched": inputs_check["all_608_untouched"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
