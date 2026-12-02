#!/usr/bin/env python3
"""Deterministic Wave 5 (Z1) dual-track evidence integration, verification, and finite-closure builder.

Reads exact published Git blobs from all 9 terminal node commits recorded in
EXECUTION_STATE.json (B0, A1..A4, G1..G4), verifies SHA-256 identities,
replays all 9 MathHarness observations.jsonl ledgers (3,135 rows), audits exact
Track A vs Track G patch overlap (C2), verifies SymPy non-multiplicativity (R5),
and emits the 3 Z1 output ports (integrated_decision, support_matrix,
handoff_bundle), raw/z1_verification_receipts.json, REPORT.md, and RESULT.json.
"""
from __future__ import annotations

import hashlib
import json
import math
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path
from typing import Any

import sympy as sp

Z1_WT = Path("/home/cosmosapjw/worktrees/vigilode-dual-z1-20261202")
Z1_DIR = Z1_WT / "research/vigilode_dual/nodes/Z1"
RAW_DIR = Z1_DIR / "raw"

sys.path.insert(0, str(Z1_WT / "tools/mathharness_vigilode"))
from mathharness_vigilode.evidence import read_ledger  # noqa: E402
from mathharness_vigilode.search import pareto  # noqa: E402

PREDECESSOR_ORDER = ("B0", "A1", "A2", "A3", "A4", "G1", "G2", "G3", "G4")
TRACK_BRANCH = {
    "B0": "research/vigilode-dual-b0-20261202",
    "A1": "research/vigilode-dual-a1-20261202",
    "A2": "research/vigilode-dual-a2-20261202",
    "A3": "research/vigilode-dual-a3-20261202",
    "A4": "research/vigilode-dual-a4-20261202",
    "G1": "research/vigilode-dual-g1-20261202",
    "G2": "research/vigilode-dual-g2-20261202",
    "G3": "research/vigilode-dual-g3-20261202",
    "G4": "research/vigilode-dual-g4-20261202",
    "Z1": "research/vigilode-dual-z1-20261202",
}


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def git_out(*args: str) -> str:
    return subprocess.check_output(["git", "-C", str(Z1_WT), *args], text=True).strip()


def git_blob(commit: str, rel_path: str) -> bytes:
    return subprocess.check_output(["git", "-C", str(Z1_WT), "show", f"{commit}:{rel_path}"])


def git_json(commit: str, rel_path: str) -> dict[str, Any]:
    return json.loads(git_blob(commit, rel_path).decode("utf-8"))


def run_cmd_capture(cmd: list[str], env_extra: dict[str, str] | None = None) -> dict[str, Any]:
    import os

    env = dict(os.environ)
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    if env_extra:
        env.update(env_extra)
    proc = subprocess.run(cmd, cwd=str(Z1_WT), env=env, capture_output=True, text=True)
    return {
        "cmd": cmd,
        "returncode": proc.returncode,
        "stdout_tail": proc.stdout.strip().splitlines()[-15:],
        "stderr_tail": proc.stderr.strip().splitlines()[-15:],
    }


def sympy_non_multiplicative_proof(a4_holdout_rows: list[dict[str, Any]]) -> dict[str, Any]:
    """Symbolically prove independent track speedups do not multiply on disjoint routed partitions."""
    p = sp.Symbol("p", positive=True)
    s_non_p2 = sp.Symbol("S_A_nonP2", positive=True)
    s_p2 = sp.Symbol("S_A_P2", positive=True)
    s_g_overlap = sp.Symbol("S_G_on_P2", positive=True)
    s_g_global = sp.Symbol("S_G_global", positive=True)

    # Geometric mean over fraction (1 - p) where Track A selects non-P2 backends (Track G inactive: gain=1)
    # and fraction p where Track A selects P2 and Track G overlap gain is hypothetical S_G_on_P2.
    gm_a_only = s_non_p2 ** (1 - p) * s_p2**p
    gm_hypothetical_joint = s_non_p2 ** (1 - p) * (s_p2 * s_g_overlap) ** p
    ratio_joint_over_a = sp.simplify(gm_hypothetical_joint / gm_a_only)
    ratio_joint_over_naive_product = sp.simplify(gm_hypothetical_joint / (gm_a_only * s_g_global))

    assert sp.simplify(ratio_joint_over_a - s_g_overlap**p) == 0
    assert sp.simplify(ratio_joint_over_naive_product - (s_g_overlap**p / s_g_global)) == 0

    # Empirical A_holdout routing breakdown for primary a3_cand1_static_tx (16 rows)
    arm_counts = Counter(r["a3_cand1"]["chosen_arm"] for r in a4_holdout_rows)
    p2_rows = arm_counts.get("p2", 0)
    total_rows = len(a4_holdout_rows)
    non_p2_rows = total_rows - p2_rows
    p_frac = sp.Rational(p2_rows, total_rows)

    # Even if an untested future CurrentW+P2 interaction yielded S_G_on_P2 = 1.0 (consistent with
    # G3's observed s04_pc_geomean_vs_g1_cand1 = 0.891x on preconditioned S04), joint gain == A_only.
    at_unit_overlap = sp.simplify(ratio_joint_over_a.subs({p: p_frac, s_g_overlap: 1}))
    assert at_unit_overlap == 1

    return {
        "symbolic_identities": {
            "gm_track_a_only": str(gm_a_only),
            "gm_hypothetical_joint": str(gm_hypothetical_joint),
            "exact_ratio_joint_over_track_a": str(ratio_joint_over_a),
            "exact_ratio_joint_over_naive_multiplicative_product": str(ratio_joint_over_naive_product),
            "verified_ratio_equals_S_G_on_P2_pow_p": True,
            "verified_at_unit_overlap_equals_1": True,
        },
        "a_holdout_16_routing_partition": {
            "total_rows": total_rows,
            "chosen_arm_counts": dict(sorted(arm_counts.items())),
            "non_p2_zero_overlap_rows": non_p2_rows,
            "non_p2_zero_overlap_fraction": float(non_p2_rows / total_rows),
            "p2_preconditioned_rows": p2_rows,
            "p2_preconditioned_fraction": str(p_frac),
            "empirical_g3_preconditioned_ablation_prior": 0.8909049131760535,
            "conclusion": (
                "Independent Track A (12.86x vs rc2_banded) and Track G (10.35x vs protected_jf; 1.23x vs p2_reuse) "
                "speedups are strictly non-multiplicative: 12/16 (75%) of A_holdout rows route to non-P2 backends "
                "(s04_dc1, sparse_lu_sym_reuse, separable_verified_paired, longitude_pc_reuse) where unpreconditioned "
                "JVP-only Krylov is not executed (0 overlap), and on the remaining 4/16 (25%) P2 rows Track A uses a "
                "stage preconditioner whereas G3 measured CurrentW+poly on preconditioned S04 at 0.891x vs G1 direct. "
                "Any joint CurrentW+P2 gain is an untested hypothesis, never claimed."
            ),
        },
    }


def audit_patch_overlap(b0_commit: str, a4_commit: str, g4_commit: str) -> dict[str, Any]:
    mb = git_out("merge-base", a4_commit, g4_commit)
    assert mb == b0_commit, f"Unexpected merge-base {mb} != {b0_commit}"

    a_files = sorted(f for f in git_out("diff", "--name-only", f"{b0_commit}..{a4_commit}", "--", "crates", "tools").splitlines() if f)
    g_files = sorted(f for f in git_out("diff", "--name-only", f"{b0_commit}..{g4_commit}", "--", "crates", "tools").splitlines() if f)
    overlap = sorted(set(a_files) & set(g_files))

    hunk_counts: dict[str, dict[str, int]] = {}
    for path in overlap:
        da = git_out("diff", "-U0", f"{b0_commit}..{a4_commit}", "--", path)
        dg = git_out("diff", "-U0", f"{b0_commit}..{g4_commit}", "--", path)
        hunk_counts[path] = {
            "track_a_hunks": sum(1 for l in da.splitlines() if l.startswith("@@")),
            "track_g_hunks": sum(1 for l in dg.splitlines() if l.startswith("@@")),
        }

    mt = subprocess.run(
        ["git", "-C", str(Z1_WT), "merge-tree", "--write-tree", "--messages", a4_commit, g4_commit],
        capture_output=True,
        text=True,
    )
    conflict_lines = [l for l in mt.stdout.splitlines() if l.startswith("CONFLICT")]
    return {
        "merge_base": mb,
        "track_a_crate_tool_files_count": len(a_files),
        "track_a_crate_tool_files": a_files,
        "track_g_crate_tool_files_count": len(g_files),
        "track_g_crate_tool_files": g_files,
        "overlapping_files": overlap,
        "overlap_hunk_counts": hunk_counts,
        "merge_tree_returncode": mt.returncode,
        "merge_tree_conflicts": conflict_lines,
        "collision_summary": (
            "Track A (21 hunks) and Track G (22 hunks, +1096/-83 lines in rodas5p_matrix_free_fast.rs and "
            "2 hunks, +17/-2 lines in lib.rs; +1113/-85 combined across both overlapping files) directly collide in "
            "crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs (Rodas5pMfFastWorkspace::attempt "
            "stage-0 dispatch lines 3591-3683: Track A threads Stage0ProbeReceipt for a3_cand2 while Track G "
            "dispatches PhysicalKrylovConfig and G3CurrentWConfig) and crates/rodas5p-integrators/src/lib.rs."
        ),
        "decision": "SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE",
    }


def replay_all_9_ledgers(state: dict[str, Any]) -> dict[str, Any]:
    per_node: dict[str, Any] = {}
    global_splits: Counter[str] = Counter()
    global_statuses: Counter[str] = Counter()
    total_rows = 0
    non_train_eligible_learning = 0
    train_eligible_learning = 0

    a4_obs_rows: list[dict[str, Any]] = []
    g4_obs_rows: list[dict[str, Any]] = []

    for nid in PREDECESSOR_ORDER:
        commit = state["nodes"][nid]["evidence_commit"]
        rel = f"research/vigilode_dual/nodes/{nid}/observations.jsonl"
        raw_bytes = git_blob(commit, rel)
        with tempfile.NamedTemporaryFile("wb", suffix=".jsonl", delete=True) as tf:
            tf.write(raw_bytes)
            tf.flush()
            rows = read_ledger(tf.name)
        if nid == "A4":
            a4_obs_rows = rows
        elif nid == "G4":
            g4_obs_rows = rows
        splits = Counter(r["record"]["split"] for r in rows)
        statuses = Counter(r["evaluation"]["status"] for r in rows)
        for r in rows:
            sp_name = r["record"]["split"]
            elig = bool(r["evaluation"]["eligible_learning"])
            if sp_name == "train":
                if elig:
                    train_eligible_learning += 1
            else:
                if elig:
                    non_train_eligible_learning += 1
        assert non_train_eligible_learning == 0, f"Holdout/non-train learning leak in {nid}!"
        global_splits.update(splits)
        global_statuses.update(statuses)
        total_rows += len(rows)
        per_node[nid] = {
            "commit": commit,
            "path": rel,
            "sha256": sha256_bytes(raw_bytes),
            "rows": len(rows),
            "splits": dict(sorted(splits.items())),
            "statuses": dict(sorted(statuses.items())),
        }

    # Exact contextual MathHarness pareto(observations, context) across A4 & G4 matched holdout contexts (no cross-context pooling)
    def summarize_ledger_pareto(obs_rows: list[dict[str, Any]], target_split: str, baseline_id: str) -> dict[str, Any]:
        ctx_list: list[dict[str, Any]] = []
        seen_keys: set[str] = set()
        for r in obs_rows:
            if r["record"]["split"] != target_split or r["evaluation"]["status"] != "MATCHED":
                continue
            c = r["evaluation"]["context"]
            if c.get("baseline_id") != baseline_id:
                continue
            ck = json.dumps(c, sort_keys=True)
            if ck not in seen_keys:
                seen_keys.add(ck)
                ctx_list.append(c)
        nondom_by_impl: Counter[str] = Counter()
        dom_by_impl: Counter[str] = Counter()
        id_to_impl = {r["observation_id"]: r["record"]["implementation"] for r in obs_rows}
        sample_frontiers: list[dict[str, Any]] = []
        for c in ctx_list:
            pf = pareto(obs_rows, c)
            for item in pf["frontier"]:
                imp = id_to_impl[item["observation_id"]]
                if item["nondominated_observed"]:
                    nondom_by_impl[imp] += 1
                else:
                    dom_by_impl[imp] += 1
            if len(sample_frontiers) < 3:
                sample_frontiers.append({
                    "scope": c["scope"],
                    "case": c["case"],
                    "target": c["target"],
                    "frontier_entries": [
                        {
                            "implementation": id_to_impl[x["observation_id"]],
                            "nondominated_observed": x["nondominated_observed"],
                            "dominated_count": len(x["dominated_by"]),
                        }
                        for x in pf["frontier"]
                    ],
                })
        return {
            "split": target_split,
            "baseline_id": baseline_id,
            "contexts_evaluated": len(ctx_list),
            "nondominated_counts_by_implementation": dict(sorted(nondom_by_impl.items())),
            "dominated_counts_by_implementation": dict(sorted(dom_by_impl.items())),
            "sample_contexts": sample_frontiers,
        }

    return {
        "mathharness_vigilode_version": "0.1.0",
        "version_manifest_path": "tools/mathharness_vigilode/VERSION_MANIFEST.json",
        "version_manifest_sha256": sha256_file(Z1_WT / "tools/mathharness_vigilode/VERSION_MANIFEST.json"),
        "upstream_general_version": "3.1.0",
        "total_ledgers_replayed": len(PREDECESSOR_ORDER),
        "total_observations": total_rows,
        "global_split_counts": dict(sorted(global_splits.items())),
        "global_status_counts": dict(sorted(global_statuses.items())),
        "train_eligible_learning_rows": train_eligible_learning,
        "non_train_eligible_learning_rows": non_train_eligible_learning,
        "holdout_feedback_leakage": False,
        "per_node_ledgers": per_node,
        "contextual_pareto_summaries": {
            "A4_holdout_vs_rc2_banded": summarize_ledger_pareto(a4_obs_rows, "holdout", "rc2_banded"),
            "G4_holdout_vs_protected_jf": summarize_ledger_pareto(g4_obs_rows, "holdout", "protected_jf"),
            "G4_holdout_vs_p2_reuse": summarize_ledger_pareto(g4_obs_rows, "holdout", "p2_reuse"),
        },
    }


def main() -> None:
    RAW_DIR.mkdir(parents=True, exist_ok=True)
    ssot = json.loads((Z1_WT / "DUAL_SSOT.json").read_text())
    state = json.loads((Z1_WT / "research/vigilode_dual/EXECUTION_STATE.json").read_text())
    c9_path = RAW_DIR / "c9_review.json"
    c9_data = json.loads(c9_path.read_text()) if c9_path.exists() else None

    # 1. Authenticate all frozen SSOT contracts and all 9 published predecessor commits/ports (C1 / R1)
    frozen_checks = {}
    for rel, expected_sha in ssot["frozen_contract_sha256"].items():
        actual_sha = sha256_file(Z1_WT / rel)
        assert actual_sha == expected_sha, f"Frozen contract mismatch: {rel}"
        frozen_checks[rel] = actual_sha

    evidence_map: dict[str, Any] = {}
    for nid in PREDECESSOR_ORDER:
        row = state["nodes"][nid]
        assert row["state"] == "TERMINAL", f"Predecessor {nid} not TERMINAL"
        commit = row["evidence_commit"]
        res = git_json(commit, f"research/vigilode_dual/nodes/{nid}/RESULT.json")
        assert res["node"] == nid and res["outcome"] == row["outcome"]
        port_checks = {}
        for pname, pinfo in row["ports"].items():
            if pinfo["availability"] == "available":
                actual_p_sha = sha256_bytes(git_blob(commit, pinfo["path"]))
                assert actual_p_sha == pinfo["sha256"], f"Port hash mismatch {nid}.{pname}"
                port_checks[pname] = {"path": pinfo["path"], "sha256": actual_p_sha, "verified": True}
            else:
                port_checks[pname] = {"availability": "unavailable", "reason": pinfo["reason"]}
        evidence_map[nid] = {
            "branch": TRACK_BRANCH[nid],
            "evidence_commit": commit,
            "outcome": row["outcome"],
            "consumed_nodes": res["consumed_nodes"],
            "claim_status": res["claim_status"],
            "ports": port_checks,
        }

    b0_commit = state["nodes"]["B0"]["evidence_commit"]
    a2_commit = state["nodes"]["A2"]["evidence_commit"]
    a3_commit = state["nodes"]["A3"]["evidence_commit"]
    a4_commit = state["nodes"]["A4"]["evidence_commit"]
    g1_commit = state["nodes"]["G1"]["evidence_commit"]
    g2_commit = state["nodes"]["G2"]["evidence_commit"]
    g3_commit = state["nodes"]["G3"]["evidence_commit"]
    g4_commit = state["nodes"]["G4"]["evidence_commit"]
    coord_base_commit = git_out("rev-parse", "HEAD")

    # Load terminal A4 and G4 ports directly from exact commits
    a4_rh = git_json(a4_commit, "research/vigilode_dual/nodes/A4/routing_holdout.json")
    a4_ss = git_json(a4_commit, "research/vigilode_dual/nodes/A4/support_scope.json")
    a4_rv = git_json(a4_commit, "research/vigilode_dual/nodes/A4/routing_verdict.json")
    a4_res = git_json(a4_commit, "research/vigilode_dual/nodes/A4/RESULT.json")

    g4_h = git_json(g4_commit, "research/vigilode_dual/nodes/G4/g0_holdout.json")
    g4_d = git_json(g4_commit, "research/vigilode_dual/nodes/G4/original_G0_decision.json")
    g4_s = git_json(g4_commit, "research/vigilode_dual/nodes/G4/generic_support.json")
    g4_res = git_json(g4_commit, "research/vigilode_dual/nodes/G4/RESULT.json")

    g3_abl = git_json(g3_commit, "research/vigilode_dual/nodes/G3/consumer_ablations.json")
    g2_res = git_json(g2_commit, "research/vigilode_dual/nodes/G2/RESULT.json")
    a2_bc = git_json(a2_commit, "research/vigilode_dual/nodes/A2/backend_candidates.json")

    # 2. Patch compatibility audit (C2), SymPy R5 proof, 9-ledger MathHarness closure (C8), structural checks (C6)
    overlap_audit = audit_patch_overlap(b0_commit, a4_commit, g4_commit)
    sympy_r5 = sympy_non_multiplicative_proof(a4_rh["a_holdout_16_rows"]["per_row"])
    mh_closure = replay_all_9_ledgers(state)

    c6_validate = run_cmd_capture(["python3", "tools/vigilode_dual.py", "validate", "--check-sources", "--check-initial-harness"])
    c6_dual_tests = run_cmd_capture(["python3", "-m", "unittest", "discover", "-s", "tools/tests", "-p", "*dual*.py", "-v"])
    c6_mh_tests = run_cmd_capture(
        ["python3", "-m", "unittest", "discover", "-s", "tools/mathharness_vigilode/tests", "-v"],
        env_extra={"PYTHONPATH": str(Z1_WT / "tools/mathharness_vigilode")},
    )
    assert c6_validate["returncode"] == 0, c6_validate
    assert c6_dual_tests["returncode"] == 0, c6_dual_tests
    assert c6_mh_tests["returncode"] == 0, c6_mh_tests

    protected_refs = {}
    for ref in ("main", "v0.2.0-scoped-rc2", "v0.3.0-exp.1"):
        protected_refs[ref] = git_out("rev-parse", ref)

    receipts = {
        "schema": "VIGILODE-DUAL-Z1-verification_receipts-v1",
        "node": "Z1",
        "track": "join",
        "z1_base_coordinator_commit": coord_base_commit,
        "frozen_contracts_verified_count": len(frozen_checks),
        "all_9_terminal_nodes_authenticated": True,
        "patch_compatibility_c2": overlap_audit,
        "sympy_non_multiplicativity_r5": sympy_r5,
        "mathharness_9ledger_closure_c8": mh_closure,
        "verification_c6": {
            "native_rust_rebuild_in_z1": "NOT_RUN_ZERO_CRATE_FILES_MODIFIED_IN_Z1",
            "reused_a4_contract_tests": "7/7 PASS on research/vigilode-dual-a4-20261202 (binary sha256=" + a4_rv["binary_sha256"] + ")",
            "reused_g4_contract_tests": "7/7 PASS on research/vigilode-dual-g4-20261202 (binary sha256=" + g4_d["binary_sha256"] + ")",
            "vigilode_dual_validate": c6_validate,
            "dual_plan_unit_tests": c6_dual_tests,
            "mathharness_unit_tests": c6_mh_tests,
        },
        "protected_refs_unchanged": protected_refs,
    }
    receipts_path = RAW_DIR / "z1_verification_receipts.json"
    receipts_path.write_text(json.dumps(receipts, indent=2) + "\n")

    # 3. Port 1: integrated_decision.json
    a4_c1_rc2 = a4_rv["holdout_summary"]["a3_cand1_vs_rc2_banded"]
    a4_c1_simple = a4_rv["holdout_summary"]["a3_cand1_vs_fixed_simple_rule"]
    a4_c1_slu = a4_rv["holdout_summary"]["a3_cand1_vs_sparse_lu_sym_reuse"]
    a4_c1_reg = a4_rv["holdout_summary"]["a3_cand1_oracle_regret"]
    a4_c1_cold = a4_rv["holdout_summary"]["a3_cand1_cold_vs_rc2_banded"]
    a4_mol_rc2 = a4_rv["historical_summary"]["mol_24_cand1_vs_rc2_banded"]
    a4_uc_rc2 = a4_rv["historical_summary"]["uc_sphere_4_cand1_vs_rc2_banded"]
    a4_uc_simple = a4_rv["historical_summary"]["uc_sphere_4_cand1_vs_fixed_simple_rule"]
    a4_uc_slu = a4_rv["historical_summary"]["uc_sphere_4_cand1_vs_sparse_lu_sym_reuse"]

    g4_c1_pjf = g4_h["g_holdout_summary_overall_36"]["g3_cand1_current_w_poly__vs__protected_jf"]
    g4_c1_p2 = g4_h["g_holdout_summary_overall_36"]["g3_cand1_current_w_poly__vs__p2_reuse"]
    g4_c2_pjf = g4_h["g_holdout_summary_overall_36"]["g3_cand2_composite_fastlane__vs__protected_jf"]
    g4_c2_p2 = g4_h["g_holdout_summary_overall_36"]["g3_cand2_composite_fastlane__vs__p2_reuse"]
    g4_c2_c1 = g4_d["head_to_head_cand2_vs_cand1_36"]
    g4_sp_sub = g4_d["shared_phi_autonomous_n_ge_128_subset_12"]
    g4_reach = g4_d["target_1e8_reachability_12_cases"]["per_arm"]

    reusable_modules_r7 = [
        {
            "module": "crates/rodas5p-core/src/sparse_direct.rs + crates/rodas5p-integrators/src/stage_clients/sparse_lu.rs",
            "track": "A (A2/A3/A4)",
            "disposition": "KEEP_VALIDATED_OPT_IN_TRACK_A",
            "evidence": (
                f"Prepared fixed-symbolic SparseLuStageClient reuse (a2_cand1_symreuse_sep: "
                f"{a2_bc['native_candidates'][0]['warm_wall_vs_rc2_banded']['geomean']:.2f}x vs rc2_banded on A2 training); "
                f"selected by a3_cand1_static_tx on 6/16 A_holdout rows (A-H2, A-H3, A-H5) and fixed oracle on A-H8."
            ),
        },
        {
            "module": "crates/vigilode/src/routing_a3.rs (VigilODE::solve_routed_causal[_with_workspace])",
            "track": "A (A3/A4)",
            "disposition": "KEEP_EXPERIMENTAL_OPT_IN_GATED_ON_SPHERE_FIX",
            "evidence": (
                f"a3_cand1_static_tx achieves {a4_c1_rc2['geomean']:.2f}x vs rc2_banded, {a4_c1_simple['geomean']:.2f}x vs fixed_simple_rule, "
                f"and {a4_c1_reg['geomean_slowdown']:.2f}x oracle regret on 16/16 A_holdout, plus {a4_mol_rc2['geomean']:.2f}x on 24/24 MOL. "
                "Requires gating routing_a3.rs:1397 (P2 -> longitude_pc_reuse) on variable-diffusivity large spheres before any preview promotion."
            ),
        },
        {
            "module": "crates/vigilode/src/spatial/ (S04 exact separable fast exit + Verified PairedReal)",
            "track": "Shared (B0/A2/A3/A4/G1)",
            "disposition": "KEEP_PRESERVED_CORE_STRENGTH",
            "evidence": (
                "Preserved unchanged in G1 and routed by Track A on A-H1 (s04_dc1: 6.39x-6.44x vs rc2) and A-H7 "
                "(separable_verified_paired: 35.04x-35.21x vs rc2); SeparableMode::Trusted strictly refused with 0 callbacks."
            ),
        },
        {
            "module": "crates/rodas5p-krylov/src/gmres_staged.rs + PhysicalKrylovConfig (G1)",
            "track": "G (G1/G3/G4)",
            "disposition": "KEEP_VALIDATED_FOUNDATION",
            "evidence": "Physical-coordinate GMRES and exact residual accounting underpin both G3/G4 candidates with 0 explicit Jacobians and 0 Newton iterations.",
        },
        {
            "module": "crates/rodas5p-integrators/src/current_w_projection.rs (G3CurrentWConfig — g3_cand1_current_w_poly)",
            "track": "G (G3/G4)",
            "disposition": "KEEP_PREFERRED_EXPERIMENTAL_JVP_CANDIDATE_MODERATE_TOL",
            "evidence": (
                f"G3 ablation: {g3_abl['honest_module_verdicts']['current_w_projection_zero_extra_jvp']['all17_unpc_geomean_vs_p2']:.2f}x vs p2_reuse unpreconditioned "
                f"(0 extra JVP, 0 hot-loop allocations). G4 holdout: {g4_c1_pjf['matched']}/36 matched, {g4_c1_pjf['wall']['median_speedup']:.2f}x median "
                f"({g4_c1_pjf['wall']['geomean_speedup']:.2f}x geomean) vs protected_jf and {g4_c1_p2['wall']['median_speedup']:.2f}x "
                f"({g4_c1_p2['wall']['geomean_speedup']:.2f}x geomean) vs p2_reuse; outperforms g3_cand2 on G_holdout. "
                "Do NOT activate on preconditioned paths (G3 ablation 0.891x vs G1 direct) and note ~1e-8 reachability floor (6/12 cases)."
            ),
        },
        {
            "module": "crates/rodas5p-integrators/src/g3_composite_fastlane.rs + adaptive_exponential.rs (pexprb54s4_fused — g3_cand2)",
            "track": "G (G3/G4)",
            "disposition": "RESEARCH_ONLY_NOT_PREFERRED_OVER_CAND1_ON_GENERIC_HOLDOUT",
            "evidence": (
                f"On G_holdout autonomous n>=128 (12 rows), shared_phi regresses in wall time on every matched row "
                f"({g4_sp_sub['pairs']['g3_cand2_composite_fastlane__vs__p2_reuse']['wall']['geomean_speedup']:.2f}x vs p2_reuse, "
                f"{g4_sp_sub['pairs']['g3_cand2_composite_fastlane__vs__g3_cand1_current_w_poly']['wall']['geomean_speedup']:.2f}x vs cand1, "
                "up to 76.7% matched phase-switch fallback and 184,962 whole-solve allocs), though it rescues 1e-8 reachability on G-H4/G-H6 (8/12 vs 6/12)."
            ),
        },
        {
            "module": "crates/rodas5p-integrators/src/low_depth_row.rs (G2)",
            "track": "G (G2)",
            "disposition": "PRESERVE_AS_NEGATIVE_RESEARCH_EVIDENCE_DO_NOT_PROMOTE",
            "evidence": (
                "G2 proved real single-pole depth floor d=5 (Lemma G2-L1) and established on the same Krylov engine that "
                "g2_cand1_row54s6_d5 loses to RODAS5P on linear/diffusion cohorts (0.72x-0.78x) due to RODAS5P's O(z^7) "
                "6th-order linear stability superconvergence, winning same-Krylov only on nonlinear R3 and P9."
            ),
        },
        {
            "module": "Excluded pre-existing modules (shared_basis.rs, resolvent_transport.rs, secant_preconditioner, low_rank_bordered.rs, invariant_module.rs, polynomial_action.rs, residual_gain.rs)",
            "track": "G3/B0 audit",
            "disposition": "DO_NOT_ACTIVATE_IN_G0_FAST_LANE",
            "evidence": "; ".join(g3_abl["honest_module_verdicts"]["excluded_by_permission_or_prior"]) + "; secant_preconditioner measured 0.824x vs p2_reuse in G3 and left inactive.",
        },
    ]

    integrated_decision = {
        "schema": "VIGILODE-DUAL-Z1-integrated_decision-v1",
        "node": "Z1",
        "track": "join",
        "dag": "VIGILODE-DUAL-v1.0",
        "outcome": "COMPLETED_POSITIVE_SCOPED",
        "consumed_nodes": {"A4": a4_commit, "G4": g4_commit},
        "timing_authority": "diagnostic_only",
        "max_native_new_candidates": 0,
        "max_theory_recipes": 0,
        "next": None,
        "next_wave": [],
        "new_nodes_created": 0,
        "new_cycle_started": False,
        "official_release_authorized": False,
        "default_route_changed": False,
        "crates_io_publish_authorized": False,
        "auto_pr_created": False,
        "integration_decision": {
            "mode": "SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE",
            "track_a_ref": {"branch": TRACK_BRANCH["A4"], "commit": a4_commit},
            "track_g_ref": {"branch": TRACK_BRANCH["G4"], "commit": g4_commit},
            "overlapping_files": overlap_audit["overlapping_files"],
            "overlap_hunk_counts": overlap_audit["overlap_hunk_counts"],
            "merge_tree_conflicts": overlap_audit["merge_tree_conflicts"],
            "rationale": (
                "B0..A4 and B0..G4 directly conflict in crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs "
                "(Rodas5pMfFastWorkspace::attempt stage-0 dispatch lines 3591-3683) and crates/rodas5p-integrators/src/lib.rs. "
                "Per CONSTITUTION.md (no automatic merge of experimental implementations) and Z1.json (max_native_new_candidates=0, "
                "no new qualification campaign, no untested combined performance claim), force-merging into an unqualified "
                "combined binary is refused. Track A and Track G remain cleanly preserved on separate audited refs with "
                "independent gated follow-up recommendations."
            ),
        },
        "complete_9_node_evidence_map": evidence_map,
        "scientific_synthesis_r2": {
            "track_a_routing_real_gains": {
                "holdout_16_a3_cand1_vs_rc2_banded_geomean": a4_c1_rc2["geomean"],
                "holdout_16_a3_cand1_vs_fixed_simple_geomean": a4_c1_simple["geomean"],
                "holdout_16_a3_cand1_vs_sparse_lu_sym_geomean": a4_c1_slu["geomean"],
                "holdout_16_a3_cand1_oracle_regret_geomean": a4_c1_reg["geomean_slowdown"],
                "holdout_16_a3_cand1_oracle_regret_worst": f"{a4_c1_reg['worst_slowdown']:.2f}x on {a4_c1_reg['worst_row']}",
                "holdout_cold_15of16_vs_rc2_geomean": a4_c1_cold["geomean"],
                "historical_mol_24_vs_rc2_geomean": a4_mol_rc2["geomean"],
                "where_simple_or_fixed_rule_wins": [
                    f"UC_S1_64x128 variable-diffusivity sphere (2/4 matched): fixed_simple_rule/sparse_lu_sym_reuse beat a3_cand1 by ~9.35x-9.63x (a3_cand1 = {a4_uc_simple['geomean']:.3f}x vs fixed_simple, {a4_uc_slu['geomean']:.3f}x vs sparse_lu_sym, {a4_uc_rc2['geomean']:.3f}x vs rc2) due to frozen routing_a3.rs:1397 P2 -> longitude_pc_reuse upgrade.",
                    "A-H8 (80x160 nonlinear variable sphere): sparse_lu_sym_reuse / fixed_simple_rule beat a3_cand1 by 1.52x-1.54x (while a3_cand1 still beats rc2_banded by 7.35x-7.53x).",
                    "A-H3 (mild nonlinear 2D periodic K=2.5): fixed oracle s04_dc1 beats a3_cand1 (sparse_lu_sym_reuse) by 1.34x-1.55x.",
                ],
                "counts_as_g0": False,
            },
            "track_g_jacobian_free_real_gains": {
                "original_G0_status": g4_d["original_G0_status"],
                "preferred_candidate_on_g_holdout": "g3_cand1_current_w_poly (companion single-method outperformed frozen primary g3_cand2_composite_fastlane)",
                "holdout_36_cand1_vs_protected_jf": {
                    "matched": g4_c1_pjf["matched"],
                    "denominator": 36,
                    "median_speedup": g4_c1_pjf["wall"]["median_speedup"],
                    "geomean_speedup": g4_c1_pjf["wall"]["geomean_speedup"],
                },
                "holdout_36_cand1_vs_p2_reuse": {
                    "matched": g4_c1_p2["matched"],
                    "denominator": 36,
                    "median_speedup": g4_c1_p2["wall"]["median_speedup"],
                    "geomean_speedup": g4_c1_p2["wall"]["geomean_speedup"],
                },
                "holdout_36_cand2_vs_protected_jf": {
                    "matched": g4_c2_pjf["matched"],
                    "denominator": 36,
                    "median_speedup": g4_c2_pjf["wall"]["median_speedup"],
                    "geomean_speedup": g4_c2_pjf["wall"]["geomean_speedup"],
                },
                "holdout_36_cand2_vs_p2_reuse": {
                    "matched": g4_c2_p2["matched"],
                    "denominator": 36,
                    "median_speedup": g4_c2_p2["wall"]["median_speedup"],
                    "geomean_speedup": g4_c2_p2["wall"]["geomean_speedup"],
                },
                "head_to_head_cand2_vs_cand1": {
                    "matched": g4_c2_c1["matched"],
                    "median": g4_c2_c1["wall"]["median_speedup"],
                    "geomean": g4_c2_c1["wall"]["geomean_speedup"],
                    "min": g4_c2_c1["wall"]["min_speedup"],
                },
                "g2_constructive_negative_preserved": g2_res["outcome"],
                "open_original_G0_criteria": [
                    "Original 2026-08-11 external generic cohort remains ISOLATED_UNREAD_PER_HOLDOUT_HYGIENE (NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED; new 36 rows cannot substitute).",
                    "G0-4 (depth_p95 <= 6 target): MISS — both cand1 and cand2 have depth_p95 = 8 on G_holdout.",
                    "G0-5 (fallback_fraction <= 0.10): non_shared_phi median = 1.000; cand2 phase-switch fallback max = 0.767 (0.990 in unmatched calibration).",
                    "G0-8 (accepted_steps <= 1.2 * protected_jf): median = 1.00 PASS, but per-row max = 2.31 (exceeds 1.20 on G-H1@1e-8=2.31, G-H5@1e-6=2.24, G-H3@1e-6=1.60).",
                    "Tight-tolerance (~1e-8) CurrentW accuracy floor: cand1 reaches <=1e-8 on 6/12 cases and cand2 on 8/12 cases vs 12/12 for protected_jf and p2_reuse.",
                    "C7 order ladders cover endpoint-only n <= 64 smooth/moderate problems; n >= 128 shared_phi order and severely stiff non-autonomous Rosenbrock order reduction remain unmeasured by C7.",
                ],
            },
        },
        "non_multiplicative_cost_benefit_r5": sympy_r5,
        "correctness_and_risk_boundaries_r6": {
            "derivative_and_assembly_separation": "Track A permits explicit sparse Jacobian assembly on declared patterns (NEVER counts as G0); Track G enforces explicit_jacobian==0 and newton_iterations==0 on all JVP-only arms, keeping rhs_only_fd (jvp_calls==0) strictly separate.",
            "zero_callback_pre_validation": "Track A causal router refuses dense_output, events, mass matrices, and SeparableMode::Trusted with callbacks_entered == 0.",
            "shift_and_epoch_integrity": "Rejected attempts and phase transitions roll back to committed (t_acc, y_acc) while preserving 100% of speculative work counters.",
            "holdout_hygiene_and_historical_preservation": (
                f"Original 2026-08-11 external holdout cohort untouched; R2/FRG/audit/RC2/v0.3.0-exp.1/main immutable; "
                f"zero holdout feedback into MathHarness "
                f"({mh_closure['non_train_eligible_learning_rows']}/{mh_closure['total_observations'] - mh_closure['global_split_counts']['train']:,} "
                f"non-train rows marked eligible_learning)."
            ),
            "timing_authority": "All single-process wall timings carry timing_authority = diagnostic_only per AGENTS.md; deterministic WorkCounters and zero hot-loop allocations remain hard invariants.",
        },
        "reusable_module_disposition_r7": reusable_modules_r7,
        "separate_owner_recommendations_r8": {
            "immediate_release_action": "NONE (do not merge to main, do not change default routes, do not tag a release, do not publish to crates.io).",
            "track_a_gated_followup_if_owner_approves": (
                "Before considering an opt-in experimental preview of VigilODE::solve_routed_causal[_with_workspace], "
                "fix routing_a3.rs:1397 so variable-diffusivity/advection large spheres do not blindly upgrade P2 -> longitude_pc_reuse "
                "(eliminating the 9.35x-9.63x UC_S1_64x128 regression and 1.54x A-H8 regret), and keep endpoint-only [t0, t1] scope explicit."
            ),
            "track_g_gated_followup_if_owner_approves": (
                "If pursuing JVP-only G0 further in a separate future mission, prioritize single-method g3_cand1_current_w_poly "
                "(rather than g3_cand2_composite_fastlane), investigate and resolve the ~1e-8 CurrentW projection floor and tight-tolerance "
                "accepted-step inflation (up to 2.31x), and keep original 2026-08-11 G0 requalification strictly gated on owner-authorized "
                "evaluation of the isolated original cohort."
            ),
            "joint_merge_note": (
                "If both tracks are ever ported onto one branch in a future mission, drop Track A's superseded Stage0ProbeReceipt "
                "(a3_cand2) hooks from rodas5p_matrix_free_fast.rs so Track A's winning a3_cand1_static_tx (which needs zero edits to "
                "rodas5p_matrix_free_fast.rs!) composes cleanly alongside Track G's CurrentW hooks—and re-qualify any combined path fresh."
            ),
        },
    }
    p_decision = Z1_DIR / "integrated_decision.json"
    p_decision.write_text(json.dumps(integrated_decision, indent=2) + "\n")

    # 4. Port 2: support_matrix.json
    support_matrix = {
        "schema": "VIGILODE-DUAL-Z1-support_matrix-v1",
        "node": "Z1",
        "track": "join",
        "consumed_nodes": {"A4": a4_commit, "G4": g4_commit},
        "timing_authority": "diagnostic_only",
        "scope_separation_rules_r3": {
            "sparse_assembly_not_g0": True,
            "semidiscrete_temporal_not_continuum_or_goal": True,
            "experimental_research_ref_not_official_release": True,
            "default_routes_untouched": a4_ss["experimental_preview_vs_release_separation"]["default_routes_untouched"],
        },
        "rows": [
            {
                "id": "shipped_production_baselines",
                "status": "PRODUCTION_UNCHANGED",
                "git_refs": protected_refs,
                "entry_points": ["Rodas5p::solve", "VigilODE::solve", "VigilODE::solve_sparse", "VigilODE::solve_method"],
                "derivative_permission": "Caller-declared (FD, JVP, banded/sparse Jacobian)",
                "output_schedules": "All existing shipped schedules (Endpoints, Uniform, Dense, Events, Mass)",
                "qualification_basis": "Pre-existing shipped tags (v0.2.0-scoped-rc2, v0.3.0-exp.1); untouched by VIGILODE-DUAL-v1.0.",
                "counts_as_g0": False,
            },
            {
                "id": "track_a_causal_router_cand1",
                "status": "EXPERIMENTAL_OPT_IN_RESEARCH_REF_ONLY",
                "git_ref": f"{TRACK_BRANCH['A4']}@{a4_commit}",
                "entry_points": ["VigilODE::solve_routed_causal", "VigilODE::solve_routed_causal_with_workspace"],
                "candidate": "a3_cand1_static_tx (companion a3_cand2_stage0probe_tx also preserved)",
                "derivative_permission": "Explicit sparse Jacobian assembly permitted under declared pattern/JVP (NEVER counts as G0)",
                "output_schedules": {
                    "supported": ["OutputSchedule::Endpoints ([t0, t1])"],
                    "refused_0_callbacks": ["dense_output (11pt)", "events", "mass_matrix", "SeparableMode::Trusted"],
                },
                "measured_holdout_and_historical": {
                    "A_holdout_16_warm_vs_rc2": f"{a4_c1_rc2['geomean']:.2f}x geomean (16/16 matched, median {a4_c1_rc2['median']:.2f}x, range {a4_c1_rc2['min']:.2f}x-{a4_c1_rc2['max']:.2f}x)",
                    "A_holdout_16_warm_vs_fixed_simple": f"{a4_c1_simple['geomean']:.2f}x geomean (16/16 matched)",
                    "A_holdout_16_oracle_regret": f"{a4_c1_reg['geomean_slowdown']:.2f}x geomean, worst {a4_c1_reg['worst_slowdown']:.2f}x ({a4_c1_reg['worst_row']})",
                    "A_holdout_cold_15of16_vs_rc2": f"{a4_c1_cold['geomean']:.2f}x geomean (A-H8@1e-07 NOT_RUN under >=2000ms guard)",
                    "MOL_24_vs_rc2": f"{a4_mol_rc2['geomean']:.2f}x geomean (24/24 matched)",
                    "UC_S1_4_vs_rc2_and_sparse": f"2/4 matched (UC_S1_64x128): {a4_uc_rc2['geomean']:.2f}x vs rc2, {a4_uc_simple['geomean']:.3f}x vs fixed_simple (~9.35x slower), {a4_uc_slu['geomean']:.3f}x vs sparse_lu_sym (~9.63x slower); UC_S1_96x192 0/2 unmatched",
                    "general_original_6": "Non-MOL general baseline preserved unchanged (d9748b44)",
                    "separate_diagnostics": "21 general_fine_supplement + 6 vr5a_oregonator_disputed excluded from qualified denominator",
                },
                "blocking_defects_for_promotion": [
                    "routing_a3.rs:1397 unconditional P2 -> longitude_pc_reuse upgrade on variable-diffusivity large spheres (UC_S1_64x128 0.104x vs sparse_lu_sym; A-H8 1.54x regret)."
                ],
                "counts_as_g0": False,
            },
            {
                "id": "track_g_jvp_current_w_cand1",
                "status": "EXPERIMENTAL_OPT_IN_RESEARCH_REF_ONLY_PREFERRED_TRACK_G",
                "git_ref": f"{TRACK_BRANCH['G4']}@{g4_commit}",
                "entry_points": ["Rodas5pMfFastWorkspace::set_g3_current_w (G3CurrentWConfig::default)"],
                "candidate": "g3_cand1_current_w_poly (companion single-method; outperformed frozen primary g3_cand2 on G_holdout)",
                "derivative_permission": "Strict JVP-only (explicit_jacobian == 0, newton_iterations == 0 verified across all 456 JVP-only G4 ledger rows [192 cand1 + 264 cand2]; 24 separate rhs_only_fd diagnostic rows excluded)",
                "output_schedules": {
                    "supported": ["OutputSchedule::Uniform(11)", "OutputSchedule::Endpoints"],
                    "refused": ["RHS-only without JVP (must use separate rhs_only_fd permission arm)"],
                },
                "measured_holdout_and_historical": {
                    "G_holdout_36_vs_protected_jf": f"{g4_c1_pjf['matched']}/36 matched, median {g4_c1_pjf['wall']['median_speedup']:.2f}x, geomean {g4_c1_pjf['wall']['geomean_speedup']:.2f}x",
                    "G_holdout_36_vs_p2_reuse": f"{g4_c1_p2['matched']}/36 matched, median {g4_c1_p2['wall']['median_speedup']:.2f}x, geomean {g4_c1_p2['wall']['geomean_speedup']:.2f}x",
                    "cold_4of6_vs_protected_jf": f"{g4_d['cold_5block_summary']['g3_cand1_current_w_poly__vs__protected_jf']['median_speedup']:.2f}x median",
                    "historical_analytic_36_vs_protected_jf": f"{g4_d['historical_suite_summary']['analytic_36']['g3_cand1_current_w_poly__vs__protected_jf']['wall']['median_speedup']:.2f}x median",
                    "internal_g3_12": f"12/12 PASS, {g4_d['historical_suite_summary']['internal_g3_12']['per_arm']['g3_cand1_current_w_poly']['median_wall_speedup_vs_protected_jf']:.2f}x median vs protected_jf",
                    "target_1e8_reachability": f"{g4_reach['g3_cand1_current_w_poly']['reached_count']}/12 cases (vs 12/12 for protected_jf & p2_reuse)",
                },
                "original_G0_status": g4_d["original_G0_status"],
                "blocking_defects_for_promotion": [
                    "Original 2026-08-11 external generic cohort isolated/unrequalified.",
                    "CurrentW ~1e-8 accuracy floor (misses 1e-8 on 6/12 G_holdout models and P8@1e-8).",
                    "G0-4 depth_p95=8 > 6 missed; G0-8 accepted-step ratio max=2.31 (>1.20 on 3 rows).",
                ],
                "counts_as_g0": "CANDIDATE_SCOPED_ONLY_ORIGINAL_G0_NOT_REQUALIFIED",
            },
            {
                "id": "track_g_jvp_composite_fastlane_cand2",
                "status": "EXPERIMENTAL_RESEARCH_REF_ONLY_NOT_PREFERRED_OVER_CAND1",
                "git_ref": f"{TRACK_BRANCH['G4']}@{g4_commit}",
                "entry_points": ["rodas5p_integrators::integrate_g3_composite_fastlane_observed"],
                "candidate": "g3_cand2_composite_fastlane (frozen G3 primary; underperformed cand1 on G_holdout)",
                "derivative_permission": "Strict JVP-only (explicit_jacobian == 0, newton_iterations == 0)",
                "output_schedules": {"supported": ["OutputSchedule::Uniform(11)", "OutputSchedule::Endpoints"]},
                "measured_holdout_and_historical": {
                    "G_holdout_36_vs_protected_jf": f"{g4_c2_pjf['matched']}/36 matched, median {g4_c2_pjf['wall']['median_speedup']:.2f}x, geomean {g4_c2_pjf['wall']['geomean_speedup']:.2f}x",
                    "G_holdout_36_vs_p2_reuse": f"{g4_c2_p2['matched']}/36 matched, median {g4_c2_p2['wall']['median_speedup']:.2f}x, geomean {g4_c2_p2['wall']['geomean_speedup']:.2f}x",
                    "autonomous_n_ge_128_12rows": (
                        f"shared_phi wall regression: {g4_sp_sub['pairs']['g3_cand2_composite_fastlane__vs__p2_reuse']['wall']['geomean_speedup']:.2f}x vs p2_reuse (4/12), "
                        f"{g4_sp_sub['pairs']['g3_cand2_composite_fastlane__vs__g3_cand1_current_w_poly']['wall']['geomean_speedup']:.2f}x vs cand1 (6/12, min 0.47x); "
                        "phase-switch fallback max 76.7% (99.0% calib); up to 184,962 whole-solve allocations"
                    ),
                    "cold_4of6_vs_p2_reuse": f"{g4_d['cold_5block_summary']['g3_cand2_composite_fastlane__vs__p2_reuse']['median_speedup']:.2f}x median (slower)",
                    "target_1e8_reachability": f"{g4_reach['g3_cand2_composite_fastlane']['reached_count']}/12 cases (rescues G-H4 & G-H6 over cand1)",
                },
                "original_G0_status": g4_d["original_G0_status"],
                "counts_as_g0": "CANDIDATE_SCOPED_ONLY_ORIGINAL_G0_NOT_REQUALIFIED",
            },
            {
                "id": "separate_rhs_only_fd_diagnostic",
                "status": "SEPARATE_PERMISSION_DIAGNOSTIC_ONLY",
                "git_ref": f"{TRACK_BRANCH['G4']}@{g4_commit}",
                "entry_points": ["vigilode::Rodas5p::solve (no Jacobian/JVP; FD dense Jacobian)"],
                "derivative_permission": "RHS-only finite difference (jvp_calls == 0; dense FD Jacobian assembled; NEVER pooled into JVP-only G0)",
                "measured_holdout_and_historical": {
                    "G_holdout_12_at_1e6_vs_protected_jf": (
                        f"{g4_h['rhs_only_fd_separate_permission_table']['summary']['rhs_only_fd__vs__protected_jf']['matched']}/12 matched, "
                        f"median {g4_h['rhs_only_fd_separate_permission_table']['summary']['rhs_only_fd__vs__protected_jf']['wall']['median_speedup']:.2f}x"
                    )
                },
                "counts_as_g0": False,
            },
        ],
    }
    p_matrix = Z1_DIR / "support_matrix.json"
    p_matrix.write_text(json.dumps(support_matrix, indent=2) + "\n")

    # 5. Port 3: handoff_bundle.json (C4, C5, C8, R9)
    backup_chain = [
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-b0",
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-w1-a1-g1",
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-w2-a2-g2",
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-w3-a3-g3",
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-w4-a4-g4",
        "/home/cosmosapjw/vigilode-preserved/20261202-vigilode-dual-w5-z1-final",
    ]
    handoff_bundle = {
        "schema": "VIGILODE-DUAL-Z1-handoff_bundle-v1",
        "node": "Z1",
        "track": "join",
        "consumed_nodes": {"A4": a4_commit, "G4": g4_commit},
        "package_release_status": {
            "official_release": False,
            "crates_io_published": False,
            "default_route_changed": False,
            "candidate_manifest_mode": "SEPARATE_AUDITED_RESEARCH_BRANCHES_NO_FORCED_MERGE",
        },
        "repository": "https://github.com/cosmosapjw-quantum/vigilode",
        "toolchain_and_offline_vendor": {
            "rust_toolchain": "1.94.1 (pinned)",
            "vendor_dir_vr6a": "/home/cosmosapjw/vigilode-preserved/20261129-vr6a-scoped-release/vendor",
            "vendor_dir_vr6c": "/home/cosmosapjw/vigilode-preserved/20261129-vr6c-scoped-delivery/extract/vigilode-scoped-rc2-offline/vendor",
            "offline_cargo_wrapper": "tools/cargo-offline.sh",
        },
        "branch_and_commit_manifest": {
            "coordinator_branch": "research/vigilode-dual-track-20261202",
            "coordinator_pre_z1_commit": coord_base_commit,
            "plan_base_commit": ssot["base_commit"],
            "node_branches": {nid: {"branch": TRACK_BRANCH[nid], "commit": state["nodes"][nid]["evidence_commit"]} for nid in PREDECESSOR_ORDER},
            "z1_branch": TRACK_BRANCH["Z1"],
            "protected_refs": protected_refs,
            "historical_locks": ssot["historical"],
        },
        "reproduction_commands": {
            "coordinator_validation": [
                "git switch research/vigilode-dual-track-20261202",
                "python3 tools/vigilode_dual.py status",
                "python3 tools/vigilode_dual.py validate --check-sources --check-initial-harness",
                "python3 -m unittest discover -s tools/tests -p '*dual*.py' -v",
                "PYTHONPATH=\"$PWD/tools/mathharness_vigilode\" python3 -m unittest discover -s tools/mathharness_vigilode/tests -v",
            ],
            "track_a_a4_reproduction": a4_res["actual_commands"],
            "track_g_g4_reproduction": g4_res["actual_commands"],
            "z1_reproduction": [
                "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/Z1/build_z1_artifacts.py"
            ],
        },
        "mathharness_closure_manifest_c8": mh_closure,
        "backup_chain": backup_chain,
        "no_raw_duplication_policy": (
            "Multi-MB raw campaign JSONs remain stored once on their owning node branches (B0..G4) and are referenced "
            "by immutable Git commit + SHA-256 rather than copied into Z1."
        ),
    }
    p_handoff = Z1_DIR / "handoff_bundle.json"
    p_handoff.write_text(json.dumps(handoff_bundle, indent=2) + "\n")

    # 6. REPORT.md
    c9_summary = c9_data["summary"] if c9_data is not None else "Pending independent read-only C9 terminal review."
    node_table = [
        "| Node | Track | Outcome | Branch | Published Commit | Observations |",
        "| :--- | :--- | :--- | :--- | :--- | ---: |",
    ]
    for nid in PREDECESSOR_ORDER:
        ev = evidence_map[nid]
        obs_n = mh_closure["per_node_ledgers"][nid]["rows"]
        track_lbl = "shared" if nid == "B0" else ("routing" if nid.startswith("A") else "g0")
        node_table.append(
            f"| `{nid}` | `{track_lbl}` | `{ev['outcome']}` | `{ev['branch']}` | `{ev['evidence_commit'][:12]}` | {obs_n} |"
        )

    report_md = f"""# VigilODE Dual-Track Node Z1 Report — Evidence Integration, Scoped Support & Finite Termination

- **DAG / Node:** `VIGILODE-DUAL-v1.0` / `Z1` (`track: join`, terminal)
- **Consumed Predecessors:** `A4` (`{a4_commit}`) & `G4` (`{g4_commit}`)
- **Outcome:** `COMPLETED_POSITIVE_SCOPED` (`next = null`, `new_nodes_created = 0`, `official_release_authorized = false`, `default_route_changed = false`)
- **Integration Decision (`C2`/`R4`):** `SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE`
- **Timing Authority:** `diagnostic_only` (no new solver or qualification campaign run in `Z1`; `max_native_new_candidates = 0`, `max_theory_recipes = 0`)

## 1. Complete 9-Node Terminal Evidence Map (`B0`, `A1..A4`, `G1..G4`)

{chr(10).join(node_table)}

- **Total Replay-Verified Observations Across 9 Ledgers:** `{mh_closure['total_observations']}` rows (`splits={mh_closure['global_split_counts']}`, `statuses={mh_closure['global_status_counts']}`, `non_train_eligible_learning_rows = {mh_closure['non_train_eligible_learning_rows']}` — zero holdout feedback).
- **MathHarness-VigilODE Closure:** `0.1.0` (`VERSION_MANIFEST.json` SHA-256 `{mh_closure['version_manifest_sha256'][:12]}`, upstream General `3.1.0` unmodified; `16/16` unit tests PASS).

## 2. Scientific Synthesis (`R2`, `R3`, `R5`)

### Track A (`routing`, `research/vigilode-dual-a4-20261202` @ `{a4_commit[:12]}`)
- **Verified Gains (`a3_cand1_static_tx`, endpoint `[t0, t1]` opt-in only, NOT G0):**
  - `16/16` `A_holdout` (warm, 15 blocks): **{a4_c1_rc2['geomean']:.2f}×** geomean vs `rc2_banded` (median `{a4_c1_rc2['median']:.2f}×`), **{a4_c1_simple['geomean']:.2f}×** vs `fixed_simple_rule`, **{a4_c1_slu['geomean']:.2f}×** vs `sparse_lu_sym_reuse`, oracle regret **{a4_c1_reg['geomean_slowdown']:.2f}×** (worst `{a4_c1_reg['worst_slowdown']:.2f}×` on `{a4_c1_reg['worst_row']}`); cold-workspace (`15/16`, `A-H8@1e-07` `NOT_RUN`): **{a4_c1_cold['geomean']:.2f}×** vs `rc2_banded`.
  - `24/24` historical `MOL`: **{a4_mol_rc2['geomean']:.2f}×** vs `rc2_banded` (`1.02×` vs `fixed_simple_rule`).
  - `0`-callback pre-validation refusals verified on `A-H1` (`dense_output`, `events`, `mass`, `SeparableMode::Trusted`).
- **Where Simple/Fixed Rules Win & Open Defects:**
  - Frozen `routing_a3.rs:1397` unconditionally upgrades `P2 -> longitude_pc_reuse` on large spheres, causing a **`0.107×` (`~9.35×` slower) regression vs `fixed_simple_rule` and `0.104×` (`~9.63×` slower) vs `sparse_lu_sym_reuse`** on `UC_S1_64x128` (`0.79×` vs `rc2_banded`, `2/4` matched; `UC_S1_96x192` `0/2` unmatched due to `rtol=1e-3` over-accuracy `1.031e-8`), plus `1.54×/1.52×` oracle regret on `A-H8`.
  - On `A-H3` (periodic 2D `K=2.5`), fixed oracle `s04_dc1` beats `a3_cand1` (`sparse_lu_sym_reuse`) by `1.34×–1.55×`.

### Track G (`g0`, `research/vigilode-dual-g4-20261202` @ `{g4_commit[:12]}`)
- **Original 2026-08-11 G0 Status:** **`{g4_d['original_G0_status']}`** (original external cohort untouched per `HOLDOUT_HYGIENE`; new 36 rows cannot substitute).
- **Verified Gains (strict JVP-only: `explicit_jacobian == 0`, `newton_iterations == 0`):**
  - Companion single-method **`g3_cand1_current_w_poly`** outperformed frozen primary `g3_cand2_composite_fastlane` on `G_holdout` (`uniform11`, 36 rows): **`{g4_c1_pjf['matched']}/36`** matched, **{g4_c1_pjf['wall']['median_speedup']:.2f}×** median (`{g4_c1_pjf['wall']['geomean_speedup']:.2f}×` geomean) vs `protected_jf` and **{g4_c1_p2['wall']['median_speedup']:.2f}×** (`{g4_c1_p2['wall']['geomean_speedup']:.2f}×` geomean) vs `p2_reuse` (cold `4/6`: `7.35×` vs `protected_jf`; `35/36` analytic `2.51×`; `12/12` internal `G3` `2.32×`).
  - Frozen primary `g3_cand2_composite_fastlane`: `{g4_c2_pjf['matched']}/36` matched, `{g4_c2_pjf['wall']['median_speedup']:.2f}×` (`{g4_c2_pjf['wall']['geomean_speedup']:.2f}×` geomean) vs `protected_jf` and `{g4_c2_p2['wall']['median_speedup']:.2f}×` (`{g4_c2_p2['wall']['geomean_speedup']:.2f}×` geomean) vs `p2_reuse`; head-to-head `cand2 vs cand1` (`27/36`): median `1.00×`, **geomean `0.92×`, min `0.47×`**.
  - `G2` constructive negative preserved (`COMPLETED_NEGATIVE_SCOPED`: proved real single-pole depth floor `d=5`; `g2_cand1_row54s6_d5` loses `0.72×–0.78×` on diffusion/linear cohorts against RODAS5P's `O(z^7)` linear superconvergence).
- **Open Original-G0 Metrics & Defects:**
  - `shared_phi` (`cand2`) regresses in wall time on every matched autonomous `n >= 128` row (`0.62×` vs `p2_reuse`, `0.67×` vs `cand1`, cold `0.86×` vs `p2_reuse`, up to `76.7%` matched fallback and `184,962` whole-solve allocs), while rescuing `1e-8` reachability on `G-H4`/`G-H6` (`8/12` vs `6/12` for `cand1`, `12/12` for `protected_jf`/`p2_reuse`).
  - `G0-4` (`depth_p95 <= 6`) MISS (`8`); `G0-5` `non_phi = 1.000` & `cand2` `switch_fb max = 0.767`; `G0-8` per-row max step ratio `2.31` (`> 1.20` on 3 rows); `C7` order ladders are endpoint-only `n <= 64`.

### Patch Compatibility (`C2`) & Non-Multiplicativity (`R5`)
- **Exact Source Overlap (`B0..A4` vs `B0..G4`):** `22` Track A files and `16` Track G files intersect on exactly **2 files** (`crates/rodas5p-integrators/src/lib.rs` and `crates/rodas5p-integrators/src/rodas5p_matrix_free_fast.rs`, `21` vs `22` hunks; `git merge-tree` reports content conflicts in both). Force-merging inside `Z1` is refused (`SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE`).
- **SymPy Non-Multiplicativity Proof:** On `A_holdout`, `12/16` (`75%`) rows route to non-`P2` backends (`0` overlap with unpreconditioned Krylov), and on the `4/16` (`25%`) `P2` rows Track A uses a stage preconditioner where `G3` already measured `CurrentW+poly` at `0.891×` vs `G1` direct. Exact joint-to-Track-A geometric ratio is `S_G_on_P2**p`, strictly non-multiplicative (`S_A * S_G` invalid).

## 3. Verification (`C6`), Terminal Closure (`R8`/`R10`) & C9 Review

- **Structural & Harness Checks:** `vigilode_dual.py validate --check-sources --check-initial-harness` PASS; `tools/tests/*dual*.py` `2/2` PASS; `tools/mathharness_vigilode/tests` `16/16` PASS; native Rust rebuild `NOT_RUN` (zero crate files edited in `Z1`; `A4` `7/7` and `G4` `7/7` contract test receipts preserved).
- **Protected Refs Unchanged:** `main` (`{protected_refs['main'][:12]}`), `v0.2.0-scoped-rc2` (`{protected_refs['v0.2.0-scoped-rc2'][:12]}`), `v0.3.0-exp.1` (`{protected_refs['v0.3.0-exp.1'][:12]}`).
- **Finite Termination:** `next = null`. No official release, no default route promotion, no PR, no new DAG node or automatic follow-up cycle.
- **Independent C9 Review:** {c9_summary}
"""
    p_report = Z1_DIR / "REPORT.md"
    p_report.write_text(report_md)

    # 7. RESULT.json (strict tools/vigilode_dual.py schema — next_action MUST be non-empty string!)
    c9_done = c9_data is not None
    stages = {
        "R1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Read and authenticated all 9 terminal node commits (B0, A1..A4, G1..G4), ports, and failed/unmatched/censored counts."},
        "R2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Synthesized verified gains on Track A (12.86x vs rc2) and Track G (cand1 10.35x vs pjf, 1.23x vs p2), where simple/fixed rules win, and open G0 items."},
        "R3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/support_matrix.json", "reason": "Separated sparse assembly (Track A, not G0), JVP-only G0 candidates, RHS-only FD diagnostic, and shipped production baselines."},
        "R4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Evaluated minimal combination and explicitly chose SEPARATE_PRESERVED_TRACK_REFS_NO_FORCED_MERGE with zero untested combined claims."},
        "R5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/raw/z1_verification_receipts.json", "reason": "Proved via SymPy disjoint-partition analysis (75% non-P2 zero overlap + G3 0.891x preconditioned ablation) that independent speedups are not multiplicative."},
        "R6": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Audited pattern/JVP exactness, 0-callback refusals, shift/epoch transaction safety, original G0 isolation, and diagnostic_only timing authority."},
        "R7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Classified all reusable mathematical modules from B0/A2/G1/G2/G3 with measured ablation dispositions without adding unused modules."},
        "R8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Decided COMPLETED_POSITIVE_SCOPED finite closure with no default route change and no official release authorized."},
        "R9": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/handoff_bundle.json", "reason": "Specified exact branch/commit manifest, offline vendor paths, reproduction commands, known defects, and backup chain."},
        "R10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Closed finite 10-node graph VIGILODE-DUAL-v1.0 with next=null, zero extra nodes, and named unresolved original G0 items."},
        "C1": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/raw/z1_verification_receipts.json", "reason": "Verified SHA-256 of DUAL_SSOT.json, all 29 frozen contracts, and all 9 published predecessor commits and output port blobs."},
        "C2": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/raw/z1_verification_receipts.json", "reason": "Computed exact B0..A4 vs B0..G4 overlap (lib.rs and rodas5p_matrix_free_fast.rs 21 vs 22 hunks, merge-tree conflict) and recorded no-forced-merge decision."},
        "C3": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/integrated_decision.json", "reason": "Preserved separate reviewed track refs (A4 c8ed3937, G4 f71dbeba) rather than force-merging conflicting stage-0 hot-loop code without qualification."},
        "C4": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/handoff_bundle.json", "reason": "Froze separate experimental candidate manifest with exact commits, support scopes, and explicit no-official-release boundary."},
        "C5": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/handoff_bundle.json", "reason": "Assembled compact reproducible handoff bundle referencing immutable Git commits without duplicating raw multi-MB campaign data."},
        "C6": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/raw/z1_verification_receipts.json", "reason": "Ran vigilode_dual validate, 2/2 dual tests, 16/16 MathHarness tests, and 9-ledger 3,135-row replay; native Rust rebuild honestly NOT_RUN (zero crate edits in Z1)."},
        "C7": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/support_matrix.json", "reason": "Consolidated actual A4/G4 measured claims into support_matrix.json keeping candidate scope, defects, and original G0 status distinct."},
        "C8": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/handoff_bundle.json", "reason": f"Closed MathHarness-VigilODE 0.1.0 state via 9-ledger replay ({mh_closure['total_observations']} rows, 0 holdout learning leakage) and contextual Pareto summaries."},
        "C9": {
            "status": "DONE" if c9_done else "NOT_RUN",
            "evidence": "research/vigilode_dual/nodes/Z1/raw/c9_review.json" if c9_done else "pending",
            "reason": c9_summary,
        },
        "C10": {"status": "DONE", "evidence": "research/vigilode_dual/nodes/Z1/RESULT.json", "reason": "Published integrated_decision.json, support_matrix.json, handoff_bundle.json, REPORT.md, and RESULT.json for coordinator CLOSED recording."},
    }

    result = {
        "node": "Z1",
        "outcome": "COMPLETED_POSITIVE_SCOPED",
        "consumed_nodes": {"A4": a4_commit, "G4": g4_commit},
        "scope": (
            "Final join and finite termination of VIGILODE-DUAL-v1.0 combining published terminal evidence from Track A "
            "(A4 c8ed39374cfd243f8e2176f2f7ab86a63b049b15) and Track G (G4 f71dbeba052ab0be58f6b6881e2dca4a4e524703) "
            "plus all 9 published node ledgers (3,135 observations). Zero new candidates, zero new campaigns, zero "
            "crate edits, separate preserved track refs (no forced merge), no default change, no official release."
        ),
        "claim_status": (
            "scoped_positive_both_tracks_separate_experimental_refs; original_G0_not_requalified_cohort_isolated; "
            "track_a_assembly_not_G0; non_multiplicative_independent_gains; no_official_release; finite_graph_closed"
        ),
        "reason": (
            f"Authenticated all 9 terminal nodes and 3,135 replay-verified MathHarness observations (0 holdout feedback). "
            f"Track A (a3_cand1_static_tx) achieved {a4_c1_rc2['geomean']:.2f}x vs rc2_banded and {a4_c1_simple['geomean']:.2f}x vs fixed_simple_rule "
            f"on 16/16 A_holdout ({a4_mol_rc2['geomean']:.2f}x on 24/24 MOL) with an open variable-sphere longitude_pc_reuse regression "
            f"(UC_S1_64x128 {a4_uc_slu['geomean']:.3f}x vs sparse_lu_sym). Track G companion g3_cand1_current_w_poly achieved "
            f"{g4_c1_pjf['wall']['median_speedup']:.2f}x vs protected_jf and {g4_c1_p2['wall']['median_speedup']:.2f}x vs p2_reuse "
            f"(26/36 matched, explicit_jacobian==0, newton==0), outperforming primary g3_cand2_composite_fastlane, while "
            f"original 2026-08-11 G0 remains NOT_REQUALIFIED_ORIGINAL_COHORT_ISOLATED with G0-4/G0-5/G0-8 and ~1e-8 floor open. "
            f"Refused forced merge over rodas5p_matrix_free_fast.rs attempt() collision; closed finite graph with next=null."
        ),
        "actual_commands": [
            f"git -C /home/cosmosapjw/worktrees/vigilode-dual-track-20261202 worktree add -b research/vigilode-dual-z1-20261202 /home/cosmosapjw/worktrees/vigilode-dual-z1-20261202 {coord_base_commit}",
            "PYTHONDONTWRITEBYTECODE=1 python3 research/vigilode_dual/nodes/Z1/build_z1_artifacts.py",
            "python3 tools/vigilode_dual.py validate --check-sources --check-initial-harness",
            "python3 -m unittest discover -s tools/tests -p '*dual*.py' -v",
            "PYTHONPATH=\"$PWD/tools/mathharness_vigilode\" python3 -m unittest discover -s tools/mathharness_vigilode/tests -v",
        ],
        "resource_limits": {
            "node_wall_cap_hours": 3,
            "max_native_new_candidates": 0,
            "actual_native_new_candidates": 0,
            "max_theory_recipes": 0,
            "actual_theory_recipes": 0,
            "new_benchmarks_executed": 0,
            "crate_files_modified": 0,
        },
        "next_action": "NONE (next=null; finite graph VIGILODE-DUAL-v1.0 closed; no automatic new node, PR, default route change, or official solver release without separate owner approval).",
        "stages": stages,
        "ports": {
            "integrated_decision": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/Z1/integrated_decision.json",
                "sha256": sha256_file(p_decision),
            },
            "support_matrix": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/Z1/support_matrix.json",
                "sha256": sha256_file(p_matrix),
            },
            "handoff_bundle": {
                "availability": "available",
                "path": "research/vigilode_dual/nodes/Z1/handoff_bundle.json",
                "sha256": sha256_file(p_handoff),
            },
        },
        "identities": {
            "coordinator_base_commit": coord_base_commit,
            "a4_commit": a4_commit,
            "g4_commit": g4_commit,
            "report_sha256": sha256_file(p_report),
            "verification_receipts_sha256": sha256_file(receipts_path),
            "mathharness_manifest_sha256": mh_closure["version_manifest_sha256"],
        },
    }
    p_res = Z1_DIR / "RESULT.json"
    p_res.write_text(json.dumps(result, indent=2) + "\n")
    print(
        json.dumps(
            {
                "status": "Z1_ARTIFACTS_BUILT",
                "outcome": result["outcome"],
                "total_observations_replayed": mh_closure["total_observations"],
                "overlap_files": overlap_audit["overlapping_files"],
                "integrated_decision_sha256": result["ports"]["integrated_decision"]["sha256"],
                "support_matrix_sha256": result["ports"]["support_matrix"]["sha256"],
                "handoff_bundle_sha256": result["ports"]["handoff_bundle"]["sha256"],
                "result_sha256": sha256_file(p_res),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
