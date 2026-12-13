#!/usr/bin/env python3
"""Node M10 (`universe`: 조합 생성기 검정) exhaustive enumerator, sharder, and verifier.

Pure read-only over frozen worktree inputs (never touches holdout/confirmatory paths,
never modifies existing worktree files, never invokes cargo/git/track.py).
Emits bitwise-deterministic compressed shard manifests and `universe.json`.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import itertools
import json
import sys
from collections import Counter, defaultdict
from copy import deepcopy
from fractions import Fraction as F
from pathlib import Path
from typing import Any

WT_DEFAULT = Path("/home/cosmosapjw/worktrees/vigilode-rc-dag-exec-20261213")
OUT_DEFAULT = WT_DEFAULT / "research/vigilode_release/20261213_rc_dag_exec/nodes/M10"

SEVEN_STATES = (
    "NATIVE_TESTED",
    "TYPE_REJECTED",
    "PROVED_EQUIVALENT",
    "UNBOUND",
    "NUMERICAL_FAILURE",
    "EXECUTION_FAILURE",
    "PENDING",
)

EXPECTED_STREAM_SHA256 = "7a290260f34d3a377a1ab79b80de18ff49c96c835af87220a4a5d750bc9c7ff3"
EXPECTED_GRAMMAR_COUNTS = {
    "G1": 24,
    "G3": 96,
    "A1": 12,
    "A2": 16,
    "ROS-IMEX": 2,
    "FrgCurrentW": 2592,
    "FrgImexPencilTx": 81,
}
EXPECTED_DIAG_CANDIDATE_ID = "002a8c19885fa278c9704eef67e836e16d5e2f89a4609cd4f12e1861c5f94fed"
NUM_SHARDS = 16


def assert_not_protected(path: Path) -> None:
    low = str(path).lower()
    if "holdout" in low or "confirmatory" in low:
        raise RuntimeError(f"OQ-6 LOCK VIOLATION: refused protected path {path}")


def read_bytes_safe(path: Path) -> bytes:
    assert_not_protected(path)
    return path.read_bytes()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(read_bytes_safe(path))


def canonical_bytes(obj: Any) -> bytes:
    return json.dumps(
        obj,
        sort_keys=True,
        separators=(",", ":"),
        ensure_ascii=False,
        allow_nan=False,
    ).encode("utf-8")


def canonical_id(obj: Any) -> str:
    return sha256_bytes(canonical_bytes(obj))


def write_deterministic_gzip(path: Path, raw_bytes: bytes) -> tuple[str, str]:
    """Write deterministic gzip (mtime=0, compresslevel=9). Returns (raw_sha256, gz_sha256)."""
    path.parent.mkdir(parents=True, exist_ok=True)
    gz_bytes = gzip.compress(raw_bytes, compresslevel=9, mtime=0)
    path.write_bytes(gz_bytes)
    return sha256_bytes(raw_bytes), sha256_bytes(gz_bytes)


def empty_seven_state_counter() -> dict[str, int]:
    return {st: 0 for st in SEVEN_STATES}


def finalize_seven_state_counter(c: Counter) -> dict[str, int]:
    out = empty_seven_state_counter()
    for k, v in c.items():
        if k not in out:
            raise ValueError(f"Illegal state {k!r} outside SEVEN_STATES")
        out[k] = int(v)
    return out


# ---------------------------------------------------------------------------
# 1. Exhaustive 7-Grammar Enumeration (2,823 raw recipes) + 16-shard partition
# ---------------------------------------------------------------------------

def classify_grammar_recipe(group: str, recipe: dict[str, Any]) -> tuple[str, str, list[str], str]:
    """Return (initial_status, downstream_owner, inactive_axes, binding_reason)."""
    p = recipe["parameters"]
    inactive_axes: list[str] = []

    if group == "FrgCurrentW":
        if not p["transpose_adaptive_tol"]:
            inactive_axes.append("stage_safety (transpose_adaptive_tol=false; unread in rodas5p_matrix_free_fast.rs L4445/L4595)")
        if p["poly_degree"] == 1:
            inactive_axes.append("contraction_gate (poly_degree=1; unread in rodas5p_matrix_free_fast.rs L4840)")
        return (
            "NATIVE_TESTED",
            "M21",
            inactive_axes,
            "All 2,592 raw FrgCurrentW configs executed natively via Rodas5pMfFastWorkspace on 24D dev panel "
            "(RESEARCH.json: 52,096 observations across base/restart/physical; 0 conditional conflicts). "
            "Dev-panel scope only; queued to M21 for broader stiff/nonnormal/preconditioned ablation.",
        )

    if group == "G3":
        if p["refresh"] == "current_W" and p["recycle"] == "within_attempt" and p["combine"] == "none":
            if p["poly_degree"] == 1:
                inactive_axes.append("poly_degree=1 (no polynomial extrapolation step)")
            return (
                "NATIVE_TESTED",
                "M21",
                inactive_axes,
                "12/96 G3 configs (refresh=current_W, recycle=within_attempt, combine=none) bound in "
                "G3CurrentWConfig and executed natively in RESEARCH.json interaction/physical sweeps "
                "(admitted=12/12). Queued to M21 for full ablation.",
            )
        unbound_parts = []
        if p["refresh"] != "current_W":
            unbound_parts.append(f"refresh={p['refresh']}")
        if p["recycle"] != "within_attempt":
            unbound_parts.append(f"recycle={p['recycle']}")
        if p["combine"] != "none":
            unbound_parts.append(f"combine={p['combine']} (requires M04+M08 shared_phi bridge)")
        return (
            "UNBOUND",
            "M21",
            inactive_axes,
            f"84/96 G3 configs not bound in G3CurrentWConfig/Rodas5pMfFastWorkspace: {', '.join(unbound_parts)} "
            "(MATHHARNESS_KO.md#L52, M00/bindings.json#inactive_axis_inventory).",
        )

    if group == "G1":
        coord = p["coordinate"]
        retain = p["retain_physical_basis"]
        exact_exit = p["exact_exit"]
        if coord == "physical" and retain:
            return (
                "PENDING",
                "M21",
                inactive_axes,
                "PhysicalKrylovConfig (rodas5p_matrix_free_fast.rs L1466) binds physical coordinate + retained "
                "physical basis + restart/exact_exit (partially crossed in physical.py, but not yet evaluated as "
                "standalone full-G1 policy per generate.py#L54 & MATHHARNESS_KO.md#L52).",
            )
        if coord == "right" and (not retain) and (not exact_exit):
            return (
                "PENDING",
                "M21",
                inactive_axes,
                "Native right-preconditioned GMRES (set_stage_preconditioner without PhysicalKrylovConfig) with "
                "ResidualAccounting::ReuseConfirmed exists natively; standalone G1 sweep pending in M21.",
            )
        reasons = []
        if coord == "right" and retain:
            reasons.append("coordinate=right + retain_physical_basis=true (FGMRES-style retained physical basis not wired)")
        if coord == "physical" and not retain:
            reasons.append("coordinate=physical + retain_physical_basis=false (PhysicalKrylovConfig always retains physical basis)")
        if coord == "right" and (not retain) and exact_exit:
            reasons.append("coordinate=right + exact_exit=true (exact_exit only exposed on PhysicalKrylovConfig)")
        return (
            "UNBOUND",
            "M21",
            inactive_axes,
            f"G1 axis combination not wired in current native consumer: {'; '.join(reasons)}.",
        )

    if group == "A1":
        return (
            "PENDING",
            "M23",
            inactive_axes,
            "Bound in crates/vigilode/src/routing_a1.rs (A1PolicyKind::CostAbstention over A1FillFeature, "
            "A1ProbeMode, margin); 0 MathHarness sweep executions so far (proposal_only in raw/grammar.jsonl.gz). "
            "Policy-only router (not an independent numerical algorithm); queued to M23.",
        )

    if group == "A2":
        if (
            p["symbolic_reuse"] is True
            and p["numeric_refresh"] == "every_shift"
            and p["separable_exit"] == "checked"
        ):
            cand = "cand1_symreuse_sep" if p["probe"] == "none" else "cand2_symreuse_sep_stage0probe"
            return (
                "PENDING",
                "M23",
                inactive_axes,
                f"Bound in crates/vigilode/src/routing_a2.rs (A2CandidatePolicy::{cand}); 0 MathHarness sweep "
                "executions so far. Queued to M23.",
            )
        return (
            "UNBOUND",
            "M23",
            inactive_axes,
            "14/16 A2 factorial policy combinations not exposed on A2CandidatePolicy in routing_a2.rs "
            "(only cand1/cand2 with symbolic_reuse=true, numeric_refresh=every_shift, separable_exit=checked are wired; "
            "SparseLuColdFlop/VerifiedCurrentSparse exist only as standalone diagnostic backend arms).",
        )

    if group == "ROS-IMEX":
        if not p["transpose_stage_budget"]:
            return (
                "PENDING",
                "M20",
                inactive_axes,
                "ARK4(3)6L[2]SA (gamma=1/4, critical_depth=5, L-stable, tau_i2=0, dense_order=3) natively bound "
                "in imex_rosenbrock.rs (M00 P05_ark43_imex smoke PASS); awaiting full M20 colored-tree/stiff sweep.",
            )
        return (
            "UNBOUND",
            "M20",
            inactive_axes,
            "ROS-IMEX transpose_stage_budget=true is not wired in ImexRosenbrockConfig (imex_rosenbrock.rs has "
            "0 references; only frg_imex_algebra_contracts.rs tests the algebraic definition).",
        )

    if group == "FrgImexPencilTx":
        return (
            "UNBOUND",
            "M23",
            inactive_axes,
            "CausalRoutePolicy::FrgImexPencilTx in crates/vigilode/src/routing_a3.rs (L1874/L1904) hardcodes "
            "ChamberMarginCertificate thresholds (0.35/0.50, margin 0.05) and does not expose runtime parameters "
            "for chamber_margin, theta_safe_max, kappa_bound, or total_stage_budget. Queued to M23.",
        )

    raise ValueError(f"Unknown grammar group: {group}")


def enumerate_and_verify_grammars(wt: Path) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    grammars_path = wt / "tools/mathharness_vigilode/MUTATION_GRAMMARS.json"
    raw_grammar_gz = dag_dir / "raw/grammar.jsonl.gz"

    gs_spec = json.loads(read_bytes_safe(grammars_path))
    raw_gz_bytes = read_bytes_safe(raw_grammar_gz)
    raw_jsonl_bytes = gzip.decompress(raw_gz_bytes)
    raw_rows = [json.loads(line) for line in raw_jsonl_bytes.splitlines()]

    # Enumerate fresh directly from MUTATION_GRAMMARS.json
    enumerated: list[dict[str, Any]] = []
    seen_ids: set[str] = set()
    group_counts: Counter = Counter()

    # Track FrgCurrentW conditional projection variants
    frg_ck_both: dict[str, list[str]] = defaultdict(list)
    frg_ck_tol_only: set[str] = set()
    frg_ck_poly_only: set[str] = set()

    for group, g in gs_spec.items():
        if not isinstance(g, dict) or "axes" not in g:
            continue
        keys = sorted(g["axes"])
        for values in itertools.product(*(g["axes"][k] for k in keys)):
            recipe = deepcopy(g["seed"])
            recipe["parameters"].update(zip(keys, values))
            rid = canonical_id(recipe)
            if rid in seen_ids:
                raise ValueError(f"Duplicate recipe_id detected: {rid}")
            seen_ids.add(rid)
            group_counts[group] += 1

            projected = deepcopy(recipe)
            pp = projected["parameters"]
            if group == "FrgCurrentW":
                # Projection 1: transpose_adaptive_tol=False -> stage_safety inactive
                p_tol = deepcopy(recipe)
                if not p_tol["parameters"]["transpose_adaptive_tol"]:
                    del p_tol["parameters"]["stage_safety"]
                frg_ck_tol_only.add(canonical_id(p_tol))

                # Projection 2: poly_degree=1 -> contraction_gate inactive
                p_poly = deepcopy(recipe)
                if p_poly["parameters"]["poly_degree"] == 1:
                    del p_poly["parameters"]["contraction_gate"]
                frg_ck_poly_only.add(canonical_id(p_poly))

                # Combined projection (matches generate.py L28-L30)
                if not pp["transpose_adaptive_tol"]:
                    del pp["stage_safety"]
                if pp["poly_degree"] == 1:
                    del pp["contraction_gate"]

            ck = canonical_id(projected)
            if group == "FrgCurrentW":
                frg_ck_both[ck].append(rid)

            status, owner, inactive_axes, reason = classify_grammar_recipe(group, recipe)
            shard = int(rid, 16) % NUM_SHARDS

            enumerated.append(
                {
                    "recipe_id": rid,
                    "group": group,
                    "recipe": recipe,
                    "conditional_key": ck,
                    "raw_binding": "native_probe" if group == "FrgCurrentW" else "proposal_only",
                    "shard": shard,
                    "initial_status": status,
                    "downstream_owner": owner,
                    "inactive_axes": inactive_axes,
                    "binding_reason": reason,
                }
            )

    # Annotate canonical representative within each FrgCurrentW conditional equivalence class
    ck_canon = {ck: min(rids) for ck, rids in frg_ck_both.items()}
    for row in enumerated:
        if row["group"] == "FrgCurrentW":
            canon_rid = ck_canon[row["conditional_key"]]
            row["conditional_canonical_id"] = canon_rid
            row["is_conditional_canonical"] = row["recipe_id"] == canon_rid
            row["conditional_class_size"] = len(frg_ck_both[row["conditional_key"]])
        else:
            row["conditional_canonical_id"] = row["recipe_id"]
            row["is_conditional_canonical"] = True
            row["conditional_class_size"] = 1

    # Strict verification against expected counts
    assert dict(group_counts) == EXPECTED_GRAMMAR_COUNTS, (
        f"Grammar count mismatch: {dict(group_counts)} != {EXPECTED_GRAMMAR_COUNTS}"
    )
    assert len(enumerated) == 2823, f"Expected 2823 grammars, got {len(enumerated)}"

    # Strict 100% comparison against raw/grammar.jsonl.gz (order, recipe_id, group, recipe, conditional_key, binding)
    assert len(raw_rows) == len(enumerated) == 2823
    reconstructed_raw_bytes = b"".join(
        canonical_bytes(
            {
                "binding": r["raw_binding"],
                "conditional_key": r["conditional_key"],
                "group": r["group"],
                "recipe": r["recipe"],
                "recipe_id": r["recipe_id"],
            }
        )
        + b"\n"
        for r in enumerated
    )
    raw_exact_byte_match = reconstructed_raw_bytes == raw_jsonl_bytes
    assert raw_exact_byte_match, "Reconstructed grammar stream does NOT match raw/grammar.jsonl.gz byte-for-byte!"

    # Verify 16-shard exact partition (0 duplicates, 0 missing, sum == 2823)
    shard_buckets: dict[int, list[str]] = {i: [] for i in range(NUM_SHARDS)}
    for r in enumerated:
        shard_buckets[r["shard"]].append(r["recipe_id"])
    all_sharded_ids = [rid for i in range(NUM_SHARDS) for rid in shard_buckets[i]]
    assert len(all_sharded_ids) == 2823
    assert len(set(all_sharded_ids)) == 2823
    assert set(all_sharded_ids) == seen_ids
    shard_counts = {str(i): len(shard_buckets[i]) for i in range(NUM_SHARDS)}
    assert sum(shard_counts.values()) == 2823

    # Verify projections
    assert len(frg_ck_tol_only) == 1728, f"Expected 1728 tol-only keys, got {len(frg_ck_tol_only)}"
    assert len(frg_ck_poly_only) == 2160, f"Expected 2160 poly-only keys, got {len(frg_ck_poly_only)}"
    assert len(frg_ck_both) == 1440, f"Expected 1440 combined conditional keys, got {len(frg_ck_both)}"

    by_status = finalize_seven_state_counter(Counter(r["initial_status"] for r in enumerated))
    by_owner = dict(sorted(Counter(r["downstream_owner"] for r in enumerated).items()))
    by_group_status = {
        grp: finalize_seven_state_counter(Counter(r["initial_status"] for r in enumerated if r["group"] == grp))
        for grp in EXPECTED_GRAMMAR_COUNTS
    }

    summary = {
        "total_raw": 2823,
        "by_family": dict(EXPECTED_GRAMMAR_COUNTS),
        "exact_sum_check": "24+96+12+16+2+2592+81 == 2823",
        "frg_current_w_projections": {
            "raw_count": 2592,
            "projected_transpose_adaptive_tol_false_only": len(frg_ck_tol_only),
            "projected_poly_degree_1_only": len(frg_ck_poly_only),
            "projected_combined_conditional_keys": len(frg_ck_both),
            "inactive_axis_duplicates_combined": 2592 - len(frg_ck_both),
            "dev_panel_conditional_conflicts_observed": 0,
            "note": (
                "In Rodas5pMfFastWorkspace (rodas5p_matrix_free_fast.rs L4445/L4595/L4840), "
                "transpose_adaptive_tol=false leaves stage_safety unread (2592->1728) and "
                "poly_degree=1 leaves contraction_gate unread (2592->2160); together they yield "
                "1440 unique conditional_keys (0 conflicts across 52,096 dev rows). Retained as "
                "empirical/implementation-specific projection, NOT a general equivalence theorem."
            ),
        },
        "raw_grammar_jsonl_gz_comparison": {
            "path": "research/vigilode_release/20261213_rc_production_dag/raw/grammar.jsonl.gz",
            "gz_sha256": sha256_bytes(raw_gz_bytes),
            "raw_jsonl_sha256": sha256_bytes(raw_jsonl_bytes),
            "row_count": len(raw_rows),
            "exact_byte_for_byte_match": raw_exact_byte_match,
        },
        "sharding": {
            "num_shards": NUM_SHARDS,
            "partition_rule": "int(recipe_id, 16) % 16",
            "shard_counts": shard_counts,
            "shard_sum": sum(shard_counts.values()),
            "duplicates": 0,
            "missing": 0,
        },
        "initial_7_state_counts": by_status,
        "by_family_7_state_counts": by_group_status,
        "by_downstream_owner": by_owner,
    }
    return enumerated, summary


# ---------------------------------------------------------------------------
# 2. Separate Mutation Streams: G2 (186), RDI (4 counterexamples + 1 baseline),
#    and Serial {D, R, A}^3 (27 compositions; 6 run vs 21 unrun at N=32, 64)
# ---------------------------------------------------------------------------

def verify_separate_streams(wt: Path) -> dict[str, Any]:
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    mh_dir = wt / "tools/mathharness_vigilode"
    sys.path.insert(0, str(mh_dir))
    from mathharness_vigilode import exact, search  # type: ignore

    # --- 2a. G2 (186 exact rational mutations of RODAS5P raw-U) ---
    coeff_path = dag_dir / "raw/coefficients.json"
    raw_g2_gz = dag_dir / "raw/g2.jsonl.gz"
    coeff = json.loads(read_bytes_safe(coeff_path))
    raw_g2_bytes = read_bytes_safe(raw_g2_gz)
    raw_g2_jsonl = gzip.decompress(raw_g2_bytes)
    raw_g2_rows = [json.loads(l) for l in raw_g2_jsonl.splitlines()]

    raw_tab = coeff["rodas5p_raw"]
    cast = lambda x: str(F(x))
    base_tab = {k: [[cast(v) for v in row] for row in raw_tab[k]] for k in ("A", "C")}
    base_tab.update(b_code=[cast(v) for v in raw_tab["b_code"]], gamma=cast(raw_tab["gamma"]))

    def rational_defect(tab: dict[str, Any], mode: str) -> str:
        d = exact.screen(tab, 5, mode)
        err = max((abs(F(x["coefficient"])) for x in d["defects"]), default=F(0))
        return str(err)

    baseline_w = rational_defect(base_tab, "W")
    baseline_j = rational_defect(base_tab, "exact-J")

    recomputed_g2: list[dict[str, Any]] = []
    for field in ("A", "C", "b_code", "gamma"):
        cols = (
            [(i, j) for i in range(8) for j in range(i)]
            if field in ("A", "C")
            else ([(i, None) for i in range(8)] if field == "b_code" else [(None, None)])
        )
        for i, j in cols:
            entry = base_tab[field] if i is None else base_tab[field][i] if j is None else base_tab[field][i][j]
            base_val = F(entry)
            choices = {base_val + F(1, 1000), base_val - F(1, 1000)}
            if j is not None:
                choices.add(F(0))
            for val in sorted(choices - {base_val}):
                mut = deepcopy(base_tab)
                if i is None:
                    mut[field] = str(val)
                elif j is None:
                    mut[field][i] = str(val)
                else:
                    mut[field][i][j] = str(val)
                recomputed_g2.append(
                    {
                        "id": canonical_id(mut),
                        "field": field,
                        "i": i,
                        "j": j,
                        "value": str(val),
                        "w": rational_defect(mut, "W"),
                        "exactJ": rational_defect(mut, "exact-J"),
                    }
                )

    assert len(recomputed_g2) == 186
    assert len({r["id"] for r in recomputed_g2}) == 186
    recomputed_g2_jsonl = b"".join(canonical_bytes(r) + b"\n" for r in recomputed_g2)
    g2_exact_byte_match = recomputed_g2_jsonl == raw_g2_jsonl
    assert g2_exact_byte_match, "Recomputed G2 stream does NOT match raw/g2.jsonl.gz byte-for-byte!"

    # Verify search.mutate_tableau subset containment
    sampled_24 = search.mutate_tableau(base_tab, 24)
    assert {r["recipe_id"] for r in sampled_24} <= {r["id"] for r in recomputed_g2}

    # Classify G2 entries: 183 fail scalar exact-J order-5 (exactJ >= 1.239e-7 >> baseline 6.010e-15);
    # 3 entries on A[7][6] tie binary64 baseline exactJ = 6.010e-15 (scalar-main blind spot -> PENDING M20 full check)
    g2_ties = [r for r in recomputed_g2 if F(r["exactJ"]) == F(baseline_j)]
    g2_macro_fail = [r for r in recomputed_g2 if F(r["exactJ"]) != F(baseline_j)]
    assert len(g2_ties) == 3 and len(g2_macro_fail) == 183
    min_macro_fail_j = min(float(F(r["exactJ"])) for r in g2_macro_fail)
    assert min_macro_fail_j > 1e-7

    g2_state_counts = empty_seven_state_counter()
    g2_state_counts["NUMERICAL_FAILURE"] = len(g2_macro_fail)
    g2_state_counts["PENDING"] = len(g2_ties)

    g2_summary = {
        "total_entries": 186,
        "by_field": dict(sorted(Counter(r["field"] for r in recomputed_g2).items())),
        "downstream_owner": "M20",
        "baseline_w_float": float(F(baseline_w)),
        "baseline_exactJ_float": float(F(baseline_j)),
        "exact_zero_w": sum(F(r["w"]) == 0 for r in recomputed_g2),
        "exact_zero_exactJ": sum(F(r["exactJ"]) == 0 for r in recomputed_g2),
        "scalar_exactJ_baseline_ties": [
            {
                "id": r["id"],
                "field": r["field"],
                "i": r["i"],
                "j": r["j"],
                "value": r["value"],
                "exactJ_float": float(F(r["exactJ"])),
                "w_float": float(F(r["w"])),
                "note": "Stage-8 entry A[7][6] ties binary64 scalar-main exact-J defect; requires full embedded/dense/nonautonomous/FSAL falsification in M20.",
            }
            for r in g2_ties
        ],
        "macro_scalar_order5_failures": {
            "count": len(g2_macro_fail),
            "min_exactJ_float": min_macro_fail_j,
            "max_exactJ_float": max(float(F(r["exactJ"])) for r in g2_macro_fail),
        },
        "initial_7_state_counts": g2_state_counts,
        "scope_caveat": "binary64 coefficients read as exact rationals; nonzero rational floor (~6.01e-15) is not a rejection of the real-valued baseline.",
        "raw_g2_jsonl_gz_comparison": {
            "path": "research/vigilode_release/20261213_rc_production_dag/raw/g2.jsonl.gz",
            "gz_sha256": sha256_bytes(raw_g2_bytes),
            "raw_jsonl_sha256": sha256_bytes(raw_g2_jsonl),
            "row_count": len(raw_g2_rows),
            "exact_byte_for_byte_match": g2_exact_byte_match,
        },
    }

    # --- 2b. RDI (4 blind-spot counterexamples + 1 ARK43 baseline) ---
    rdi_path = dag_dir / "raw/rdi.json"
    rdi_bytes = read_bytes_safe(rdi_path)
    rdi_data = json.loads(rdi_bytes)
    reports_by_id = {
        rep["recipe_id"]: rep
        for rep in rdi_data["native_directed_interval"]["interval_reports"]
    }
    assert len(rdi_data["recipes"]) == 5
    assert len(rdi_data["eliminated_by_full_probes"]) == 4
    assert rdi_data["eliminated_by_full_probes"] == rdi_data["survivors_under_scalar_main"] == [
        "color-balanced",
        "embedded",
        "dense-interior",
        "compose-blind-spots",
    ]
    assert rdi_data["holdout_executions"] == 0

    rdi_baseline = None
    rdi_counterexamples = []
    for rec in rdi_data["recipes"]:
        rep = reports_by_id[rec["recipe_id"]]
        entry = {
            "name": rec["name"],
            "round": rec["round"],
            "recipe_id": rec["recipe_id"],
            "edit_count": len(rec["edits"]),
            "equal_scalar_main_detected": rec["equal_scalar_main_detected"],
            "full_probe_detected": rec["full_probe_detected"],
            "b_blowup_coeff": rec["b_blowup_coeff"],
            "b_hat_blowup_coeff": rec["b_hat_blowup_coeff"],
            "tree_main_max": rec["tree_main_max"],
            "tree_embedded_max": rec["tree_embedded_max"],
            "tree_dense_max": rec["tree_dense_max"],
            "native_interval_status": rep["status"],
            "native_interval_passes": rep["passes"],
            "exact_stiff_blowup_classified": rep.get("exact_stiff_blowup_classified", False),
            "downstream_owner": "M20",
        }
        if rec["name"] == "baseline":
            entry["initial_status"] = "NATIVE_TESTED"
            rdi_baseline = entry
        else:
            entry["initial_status"] = "NUMERICAL_FAILURE"
            entry["regression_role"] = "mandatory_m20_falsification_witness"
            rdi_counterexamples.append(entry)

    assert rdi_baseline is not None and len(rdi_counterexamples) == 4
    rdi_state_counts = empty_seven_state_counter()
    rdi_state_counts["NATIVE_TESTED"] = 1
    rdi_state_counts["NUMERICAL_FAILURE"] = 4

    rdi_summary = {
        "protocol": rdi_data["protocol"],
        "tableau_sha256": rdi_data["tableau_sha256"],
        "delta": rdi_data["delta"],
        "baseline": rdi_baseline,
        "counterexamples_count": 4,
        "counterexamples": rdi_counterexamples,
        "native_interval_status_counts": dict(sorted(Counter(r["status"] for r in reports_by_id.values()).items())),
        "initial_7_state_counts_including_baseline": rdi_state_counts,
        "downstream_owner": "M20",
        "raw_rdi_json_sha256": sha256_bytes(rdi_bytes),
    }

    # --- 2c. Serial {D, R, A}^3 equal-thirds compositions (27 total) ---
    sel_path = dag_dir / "raw/selection.json"
    refined_path = dag_dir / "REFINED.json"
    research_path = dag_dir / "RESEARCH.json"
    sel_data = json.loads(read_bytes_safe(sel_path))
    refined_data = json.loads(read_bytes_safe(refined_path))
    research_data = json.loads(read_bytes_safe(research_path))

    code_map = {"DOPRI5": "D", "RODAS5P": "R", "ARK43": "A"}
    sel_selected_ids = {r["recipe_id"] for r in sel_data["selected"]}
    sel_all_ids = {r["recipe_id"] for r in sel_data["selected"] + sel_data["not_selected"]}
    refined_paths = list(refined_data["selected"])
    assert set(refined_paths) == {"DDD", "RRR", "AAA", "ADA", "RDD", "ARD"}
    assert len(refined_paths) == 6

    serial_entries: list[dict[str, Any]] = []
    for path_tuple in itertools.product(("DOPRI5", "RODAS5P", "ARK43"), repeat=3):
        recipe = {"family": "serial_equal_thirds", "parameters": {"path": list(path_tuple)}}
        rid = canonical_id(recipe)
        assert rid in sel_all_ids, f"Missing serial recipe_id {rid} in selection.json"
        short = "".join(code_map[m] for m in path_tuple)
        is_homog = len(set(short)) == 1
        in_first6 = rid in sel_selected_ids
        run_n32_64 = short in refined_paths
        serial_entries.append(
            {
                "path_short": short,
                "path": list(path_tuple),
                "recipe_id": rid,
                "is_homogeneous_control": is_homog,
                "in_initial_diversity_first6": in_first6,
                "run_n_1_2_4_8_16": True,
                "run_n_32_64": run_n32_64,
                "initial_status_n_1_16": "NATIVE_TESTED",
                "initial_status_n_32_64": "NATIVE_TESTED" if run_n32_64 else "PENDING",
                "downstream_owner": "M20",
            }
        )

    assert len(serial_entries) == 27
    run_6 = [e["path_short"] for e in serial_entries if e["run_n_32_64"]]
    unrun_21 = [e["path_short"] for e in serial_entries if not e["run_n_32_64"]]
    assert len(run_6) == 6 and len(unrun_21) == 21

    serial_n32_64_states = empty_seven_state_counter()
    serial_n32_64_states["NATIVE_TESTED"] = 6
    serial_n32_64_states["PENDING"] = 21

    serial_summary = {
        "total_compositions": 27,
        "alphabet": ["DOPRI5 (D)", "RODAS5P (R)", "ARK43 (A)"],
        "downstream_owner": "M20",
        "n_1_2_4_8_16_sweep": {
            "exhaustive": True,
            "run_count": 27,
            "cases": ["noncommuting", "nonlinear", "nonnormal", "stiff"],
            "total_rows": research_data["serial"]["rows"],
            "refinement_discrepancy": research_data["serial"]["refinement_discrepancy"],
            "stiff_pass_at_n16": research_data["serial"]["cases"]["stiff"]["grid_pass"],
        },
        "n_32_64_refinement": {
            "exhaustive": False,
            "budget": 6,
            "previously_run_count": 6,
            "previously_run_paths": sorted(run_6),
            "unrun_count": 21,
            "unrun_paths": sorted(unrun_21),
            "overlap_n16_checked": refined_data["overlap_checked"],
            "stiff_n64_passers_among_6": ["RRR"],
            "initial_7_state_counts_n_32_64": serial_n32_64_states,
            "selection_bias_record": (
                "Initial diversity-only budget-6 selection (ARD, RDA, ADR, DRA, RAD, DAR in raw/selection.json) "
                "missed ALL THREE homogeneous optima (DDD on noncommuting, RRR on nonlinear/nonnormal/stiff, AAA) "
                "as well as mixed optima RDD and ADA. Refined protocol reserves 3 homogeneous controls (DDD, RRR, AAA) "
                "first, then fills remaining budget; 21/27 paths remain unrun and strictly unjudged at N=32,64."
            ),
        },
        "compositions": serial_entries,
        "raw_selection_json_sha256": sha256_bytes(read_bytes_safe(sel_path)),
    }

    return {
        "G2": g2_summary,
        "RDI": rdi_summary,
        "serial_DRA3": serial_summary,
    }


# ---------------------------------------------------------------------------
# 3. Exhaustive 7,315 Module Masks (space.py) + 16-shard partition + 7-state
# ---------------------------------------------------------------------------

NATIVE_TESTED_MASKS: dict[tuple[str, frozenset[str]], str] = {
    (
        "generic_jvp",
        frozenset(),
    ): "M00 P04_dopri5_solve + RESEARCH.json serial DDD/RRR/AAA core IVP integration",
    (
        "generic_jvp",
        frozenset({"M04"}),
    ): "M00 P07_shared_basis_and_gmres + RESEARCH.json Rodas5pMfFastWorkspace reuse/G3 sweeps",
    (
        "generic_jvp",
        frozenset({"M03", "M04"}),
    ): "M00 P06_low_depth_row (Row54S6D5 JVP-only 6-stage depth-5 driver, jacobian_builds=0)",
    (
        "generic_jvp",
        frozenset({"M04", "M10"}),
    ): "RESEARCH.json FrgCurrentW 2,592-config sweep (52,096 observations with M10 transpose_adaptive_tol)",
    (
        "mass_index1",
        frozenset({"M05"}),
    ): "M00 P03_solve_row_scaled (MassDenseLuClient power-of-two row-scaled constant mass 2^20)",
    (
        "mass_index1",
        frozenset({"M05", "M22"}),
    ): "M00 P02_solve_mass_fast (VigilODE::solve_mass_fast singular index-1 DAE M=diag(1,0))",
    (
        "coupled_trace",
        frozenset({"M04"}),
    ): "M00 P10_vigilode_coupled (causal raw-U coupled adaptive solver, JVP-only)",
}


def classify_module_mask(
    row: dict[str, Any], zero_active_modules: set[str]
) -> tuple[str, str, list[str], list[str], list[str]]:
    """Classify one space.py mask into exact 7-state status, owner, incompat_rules, unbound_rules, reasons."""
    fam = row["family"]
    mods = set(row["modules"])
    rem = frozenset(row["removable"])

    # Exact disjoint downstream owner partition aligned with DAG.json
    if fam == "generic_jvp":
        if "M03" in mods or not rem:
            owner = "M20"
        elif "M04" in mods or "M10" in mods:
            owner = "M21"
        elif "M06" in mods or "M08" in mods:
            owner = "M22"
        else:
            owner = "M23"
    elif fam == "imex_pencil":
        owner = "M21"
    elif fam == "mass_index1":
        owner = "M20"
    elif fam in (
        "mol_separable",
        "spatial_adjoint",
        "chart_packet",
        "coupled_trace",
        "retro_fourier",
        "dae_mol",
        "packet_spatial",
    ):
        owner = "M22"
    elif fam == "hybrid_events":
        owner = "M23"
    elif fam == "missing_bridge":
        if "M24" in mods:
            owner = "M23"
        elif "M18" in mods:
            owner = "M20"
        else:
            owner = "M22"
    else:
        raise ValueError(f"Unknown family: {fam}")

    # Step 1: Hard domain/type incompatibilities anchored in M00/bindings.json + MATHHARNESS_KO.md#L41
    incompat_rules: list[str] = []
    reasons: list[str] = []

    if {"M03", "M18"} <= mods:
        incompat_rules.append("R_TYPE_M18_M03")
        reasons.append(
            "R_TYPE_M18_M03: M03 (LowDepthRow/PPSW1/PTSW2B/rdi_mixed) requires identity mass M=I; "
            "incompatible with constant/singular mass M18 (M00/bindings.json#M03, MATHHARNESS_KO.md#L41)."
        )
    if {"M07", "M18"} <= mods:
        incompat_rules.append("R_TYPE_M18_M07")
        reasons.append(
            "R_TYPE_M18_M07: M07 full-space polynomial relation P(A)=0 for (I-sA)^-1 assumes explicit ODE "
            "(invertible M=I); incompatible with singular mass M18 (M00/bindings.json#M07, MATHHARNESS_KO.md#L41)."
        )
    if {"M08", "M18"} <= mods:
        incompat_rules.append("R_TYPE_M18_M08")
        reasons.append(
            "R_TYPE_M18_M08: M08 matrix exponential/phi_k(hA) assumes explicit ODE generator (invertible M); "
            "incompatible with singular mass M18 (M00/bindings.json#M08, MATHHARNESS_KO.md#L41)."
        )
    if {"M16", "M18"} <= mods:
        incompat_rules.append("R_TYPE_M18_M16")
        reasons.append(
            "R_TYPE_M18_M16: M16 noncyclic Fourier-Volterra integral form y(t)=y0+int f assumes explicit ODE M=I; "
            "incompatible with singular algebraic constraints M18 (M00/bindings.json#M16, MATHHARNESS_KO.md#L41)."
        )
    if {"M18", "M24"} <= mods:
        incompat_rules.append("R_TYPE_M24_M18")
        reasons.append(
            "R_TYPE_M24_M18: M24 (vigilode-hybrid::Model) is a fixed identity-mass generated reflecting-path ODE "
            "without mass-matrix support; incompatible with DAE/mass M18 (M00/bindings.json#M24, vigilode-hybrid/src/model.rs)."
        )
    if "M24" in mods and (mods & {"M19", "M20", "M21"}):
        sp = sorted(mods & {"M19", "M20", "M21"})
        incompat_rules.append("R_TYPE_M24_SPATIAL")
        reasons.append(
            f"R_TYPE_M24_SPATIAL: M24 (vigilode-hybrid) generated-model certificates do not extend to arbitrary "
            f"meshes or spatial PDE operators {sp} (M00/bindings.json#M24)."
        )

    if incompat_rules:
        return "TYPE_REJECTED", owner, incompat_rules, [], reasons

    # Step 2: Unbound modules / unwired cross-module consumers anchored in M00/bindings.json
    unbound_rules: list[str] = []

    zero_hits = sorted(mods & zero_active_modules)
    if zero_hits:
        unbound_rules.append("U1_ZERO_ACTIVE_MODULE")
        reasons.append(
            f"U1_ZERO_ACTIVE_MODULE: modules {zero_hits} have 0 ACTIVE_RUNTIME_CONSUMER in M00/bindings.json "
            "(M07: 0/5, M15: 0/8 [retro-dictionary gated], M16: 0/4)."
        )
    if "M24" in mods and "M17" in mods:
        unbound_rules.append("U2_UNWIRED_M24_M17")
        reasons.append(
            "U2_UNWIRED_M24_M17: crates/vigilode-hybrid (M24) has no Cargo dependency or runtime consumer "
            "connecting dense/polynomial events (M17)."
        )
    if "M24" in mods and (mods & {"M06", "M08"}):
        other = sorted(mods & {"M06", "M08"})
        unbound_rules.append("U2_UNWIRED_M24_KERNEL")
        reasons.append(
            f"U2_UNWIRED_M24_KERNEL: crates/vigilode-hybrid (M24) does not bind {other}."
        )
    if {"M13", "M14"} <= mods:
        unbound_rules.append("U3_UNWIRED_M13_M14")
        reasons.append(
            "U3_UNWIRED_M13_M14: no native consumer bridges M13 collective/packet models with M14 vigilode-coupled."
        )
    if {"M13", "M19"} <= mods:
        unbound_rules.append("U3_UNWIRED_M13_M19")
        reasons.append(
            "U3_UNWIRED_M13_M19: no native consumer bridges M13 collective cubic/packet windows to M19 MolOperator grids."
        )
    if "M18" in mods and (mods & {"M04", "M06", "M12", "M14", "M20", "M21"}):
        m_id = sorted(mods & {"M04", "M06", "M12", "M14", "M20", "M21"})
        unbound_rules.append("U4_UNWIRED_M18_IDENTITY_MASS_CONSUMERS")
        reasons.append(
            f"U4_UNWIRED_M18_IDENTITY_MASS_CONSUMERS: modules {m_id} currently bind only M=I pencils in "
            "M00/bindings.json; constant/singular-M18 consumer bridge is unimplemented."
        )
    if "M06" in mods and (mods & {"M03", "M12", "M13", "M14", "M19", "M20", "M21"}):
        other = sorted(mods & {"M03", "M12", "M13", "M14", "M19", "M20", "M21"})
        unbound_rules.append("U5_UNWIRED_M06_BRIDGE")
        reasons.append(
            f"U5_UNWIRED_M06_BRIDGE: M06 has 1/5 active consumer (CayleyTransport in rodas5p_lagged; 4/5 unbound) "
            f"and is not wired to {other}."
        )
    if "M11" in mods and (mods & {"M03", "M06", "M08", "M14", "M20", "M21"}):
        other = sorted(mods & {"M03", "M06", "M08", "M14", "M20", "M21"})
        unbound_rules.append("U6_UNWIRED_M11_BUDGET")
        reasons.append(
            f"U6_UNWIRED_M11_BUDGET: M11 has 12/14 BUILDING_BLOCK_UNBOUND sources and no wired continuous-residual "
            f"trajectory bridge with {other}."
        )
    if "M10" in mods and (mods & {"M03", "M08", "M12", "M13", "M14", "M18", "M20"}):
        other = sorted(mods & {"M03", "M08", "M12", "M13", "M14", "M18", "M20"})
        unbound_rules.append("U7_UNWIRED_M10_DUAL")
        reasons.append(
            f"U7_UNWIRED_M10_DUAL: M10 has 6/8 BUILDING_BLOCK_UNBOUND sources (active only in frg_connection/evo_wave05) "
            f"and is not wired to {other}."
        )
    if "M08" in mods and (mods & {"M03", "M12", "M13", "M14", "M20", "M21"}):
        other = sorted(mods & {"M03", "M12", "M13", "M14", "M20", "M21"})
        unbound_rules.append("U8_UNWIRED_M08_PHI")
        reasons.append(
            f"U8_UNWIRED_M08_PHI: M08 has 9/15 BUILDING_BLOCK_UNBOUND sources and no combined IVP consumer bridging {other}."
        )
    if fam == "chart_packet" and (mods & {"M04", "M22"}):
        other = sorted(mods & {"M04", "M22"})
        unbound_rules.append("U9_UNWIRED_CHART_PACKET")
        reasons.append(
            f"U9_UNWIRED_CHART_PACKET: M12+M13 collective/packet active drivers use direct O(N) block+rank-2 "
            f"algebra (M05), not {other}."
        )
    if "M21" in mods and (mods & {"M12", "M17"}):
        other = sorted(mods & {"M12", "M17"})
        unbound_rules.append("U10_UNWIRED_M21_ADJOINT")
        reasons.append(
            f"U10_UNWIRED_M21_ADJOINT: M21 spatial adjoint/primal replay is not wired to {other} (M00/bindings.json#M21)."
        )
    if "M03" in mods and (mods & {"M14", "M20"} or fam == "imex_pencil"):
        other = sorted((mods & {"M14", "M20"}) | ({"imex_pencil"} if fam == "imex_pencil" else set()))
        unbound_rules.append("U11_UNWIRED_M03_DRIVER")
        reasons.append(
            f"U11_UNWIRED_M03_DRIVER: M03 (LowDepthRow/PPSW1) is not wired to {other} (M00/bindings.json#M03)."
        )
    if fam == "imex_pencil" and "M14" in mods:
        unbound_rules.append("U12_UNWIRED_IMEX_M14")
        reasons.append(
            "U12_UNWIRED_IMEX_M14: MatrixFreeKrylovImexLinear (imex_pencil) is not wired to vigilode-coupled (M14)."
        )

    if unbound_rules:
        return "UNBOUND", owner, [], unbound_rules, reasons

    # Step 3: Exact NATIVE_TESTED combinations verified in M00 smoke or RESEARCH.json
    if (fam, rem) in NATIVE_TESTED_MASKS:
        return (
            "NATIVE_TESTED",
            owner,
            [],
            [],
            [f"NATIVE_VERIFIED: {NATIVE_TESTED_MASKS[(fam, rem)]}"],
        )

    # Step 4: PENDING (all modules have active runtime consumers & compatible domains; queued for execution)
    pending_reasons = [
        f"PENDING_CONSUMER_VERIFICATION: all modules {sorted(mods)} have active runtime consumers in "
        f"M00/bindings.json with no domain conflict; queued for {owner}."
    ]
    if "M18" in mods and "M17" in mods:
        pending_reasons.append(
            "DOMAIN_CAVEAT: solve_mass_fast refuses events (delegates to protected sequential dense RODAS5P); "
            "dae_evolution requires --features polynomial-events."
        )
    if "M24" in mods and "M14" in mods:
        pending_reasons.append(
            "FEATURE_CAVEAT: crates/vigilode-hybrid/src/native.rs wires vigilode_coupled behind "
            "#[cfg(feature=\"native\")] (separate workspace, Cargo.toml rust-version=1.99.0 vs host 1.94.1)."
        )
    return "PENDING", owner, [], [], pending_reasons


def enumerate_and_verify_masks(wt: Path, bindings: dict[str, Any]) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    mh_dir = wt / "tools/mathharness_vigilode"
    sys.path.insert(0, str(dag_dir))
    sys.path.insert(0, str(mh_dir))
    import space  # type: ignore

    space_json_path = dag_dir / "SPACE.json"
    space_json = json.loads(read_bytes_safe(space_json_path))

    mod_info = bindings["modules"]
    zero_active_modules = {
        m
        for m, v in mod_info.items()
        if v["consumer_classification_counts"]["ACTIVE_RUNTIME_CONSUMER"] == 0
    }
    assert zero_active_modules == {"M07", "M15", "M16"}

    stream_digest = hashlib.sha256()
    seen_ids: set[str] = set()
    family_counts: Counter = Counter()
    occurrences: Counter = Counter()
    pairs: set[tuple[str, str]] = set()
    shard_buckets: dict[int, list[str]] = {i: [] for i in range(NUM_SHARDS)}

    tagged_masks: list[dict[str, Any]] = []
    missing_bridge_details: list[dict[str, Any]] = []

    for row in space.records():
        mid = row["id"]
        assert mid not in seen_ids, f"Duplicate mask id {mid}"
        seen_ids.add(mid)
        family_counts[row["family"]] += 1
        occurrences.update(row["modules"])
        pairs.update(itertools.combinations(row["modules"], 2))
        stream_digest.update(canonical_bytes(row) + b"\n")

        shard = int(mid, 16) % NUM_SHARDS
        shard_buckets[shard].append(mid)

        status, owner, incompat_rules, unbound_rules, reasons = classify_module_mask(
            row, zero_active_modules
        )
        tagged = {
            "id": mid,
            "version": row["version"],
            "family": row["family"],
            "modules": row["modules"],
            "removable": row["removable"],
            "scope": row["scope"],
            "space_py_status": row["status"],
            "shard": shard,
            "initial_status": status,
            "downstream_owner": owner,
            "incompatibility_rules": incompat_rules,
            "unbound_rules": unbound_rules,
            "reasons": reasons,
        }
        tagged_masks.append(tagged)
        if row["family"] == "missing_bridge":
            missing_bridge_details.append(
                {
                    "id": mid,
                    "pair": row["removable"],
                    "shard": shard,
                    "initial_status": status,
                    "downstream_owner": owner,
                    "incompatibility_rules": incompat_rules,
                    "unbound_rules": unbound_rules,
                    "reasons": reasons,
                }
            )

    computed_stream_sha256 = stream_digest.hexdigest()
    assert computed_stream_sha256 == EXPECTED_STREAM_SHA256 == space_json["stream_sha256"], (
        f"stream_sha256 mismatch: {computed_stream_sha256} != {EXPECTED_STREAM_SHA256}"
    )
    assert len(tagged_masks) == 7315 == space_json["masks"]
    assert family_counts["missing_bridge"] == 19 == space_json["bridge_questions"]
    assert len(pairs) == 325 == space_json["represented_pairs"]
    assert dict(occurrences) == space_json["occurrences"]

    non_bridge_counts = {k: v for k, v in family_counts.items() if k != "missing_bridge"}
    assert non_bridge_counts == space_json["families"]
    assert sum(non_bridge_counts.values()) == 7296

    # Verify exact 16-shard partition (0 overlap, 0 drop, sum == 7315)
    all_sharded = [mid for i in range(NUM_SHARDS) for mid in shard_buckets[i]]
    assert len(all_sharded) == 7315
    assert len(set(all_sharded)) == 7315
    assert set(all_sharded) == seen_ids
    shard_counts = {str(i): len(shard_buckets[i]) for i in range(NUM_SHARDS)}
    assert sum(shard_counts.values()) == 7315

    by_status = finalize_seven_state_counter(Counter(m["initial_status"] for m in tagged_masks))
    by_owner = dict(sorted(Counter(m["downstream_owner"] for m in tagged_masks).items()))
    by_family_status = {
        fam: finalize_seven_state_counter(
            Counter(m["initial_status"] for m in tagged_masks if m["family"] == fam)
        )
        for fam in list(space.FAMILIES) + ["missing_bridge"]
    }
    by_owner_status = {
        ow: finalize_seven_state_counter(
            Counter(m["initial_status"] for m in tagged_masks if m["downstream_owner"] == ow)
        )
        for ow in ("M20", "M21", "M22", "M23")
    }
    incompat_rule_counts = dict(
        sorted(Counter(r for m in tagged_masks for r in m["incompatibility_rules"]).items())
    )
    unbound_rule_counts = dict(
        sorted(Counter(r for m in tagged_masks for r in m["unbound_rules"]).items())
    )

    summary = {
        "total_masks": 7315,
        "problem_family_masks": 7296,
        "missing_bridge_questions": 19,
        "families": dict(sorted(non_bridge_counts.items())),
        "represented_unordered_pairs": 325,
        "total_possible_unordered_pairs_m01_m26": 325,
        "uncovered_pairs": [],
        "stream_sha256": computed_stream_sha256,
        "stream_sha256_matches_space_json": True,
        "occurrences_match_space_json": True,
        "zero_active_consumer_modules_from_m00": sorted(zero_active_modules),
        "sharding": {
            "num_shards": NUM_SHARDS,
            "partition_rule": "int(mask_id, 16) % 16",
            "shard_counts": shard_counts,
            "shard_sum": sum(shard_counts.values()),
            "duplicates": 0,
            "missing": 0,
        },
        "initial_7_state_counts": by_status,
        "by_family_7_state_counts": by_family_status,
        "by_downstream_owner": by_owner,
        "by_downstream_owner_7_state_counts": by_owner_status,
        "incompatibility_rule_hit_counts": incompat_rule_counts,
        "unbound_rule_hit_counts": unbound_rule_counts,
        "missing_bridge_19_resolution_table": missing_bridge_details,
    }
    return tagged_masks, summary


# ---------------------------------------------------------------------------
# 4. Reserved Controls, Exhaustive vs Sampled/Budgeted Spaces, & M20-M23 Queues
# ---------------------------------------------------------------------------

def build_controls_budgets_and_queues(
    wt: Path,
    grammars: list[dict[str, Any]],
    masks: list[dict[str, Any]],
    streams: dict[str, Any],
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Any]]:
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    diag_data = json.loads(read_bytes_safe(dag_dir / "DIAGNOSTIC.json"))

    # Verify candidate 002a8c19885fa278c9704eef67e836e16d5e2f89a4609cd4f12e1861c5f94fed exactly
    diag_jobs_by_id = {j["id"]: j for j in diag_data["jobs"]}
    cand_job = diag_jobs_by_id[EXPECTED_DIAG_CANDIDATE_ID]
    cand_job_no_id = {k: v for k, v in cand_job.items() if k != "id"}
    assert canonical_id(cand_job_no_id) == EXPECTED_DIAG_CANDIDATE_ID
    grammar_by_id = {g["recipe_id"]: g for g in grammars}
    cand_base = grammar_by_id[cand_job["base"]]
    assert cand_base["group"] == "FrgCurrentW"
    assert cand_base["recipe"]["parameters"]["transpose_adaptive_tol"] is False
    assert cand_base["recipe"]["parameters"]["stage_safety"] == 0.001

    serial_by_short = {c["path_short"]: c for c in streams["serial_DRA3"]["compositions"]}

    reserved_controls = {
        "policy": (
            "Mandatory reserved seats in every exploration/selection budget; controls cannot be evicted by "
            "diversity or prior heuristics (REFINE.md, MATHHARNESS_KO.md#L57)."
        ),
        "controls": [
            {
                "name": "DDD",
                "kind": "serial_homogeneous_control",
                "recipe_id": serial_by_short["DDD"]["recipe_id"],
                "path": ["DOPRI5", "DOPRI5", "DOPRI5"],
                "reserved_slot": "budget6_slot_1",
                "owners": ["M20", "M30"],
                "role": "Explicit nonstiff order-5 homogeneous baseline (won noncommuting at N=2, depth=42).",
            },
            {
                "name": "RRR",
                "kind": "serial_homogeneous_control",
                "recipe_id": serial_by_short["RRR"]["recipe_id"],
                "path": ["RODAS5P", "RODAS5P", "RODAS5P"],
                "reserved_slot": "budget6_slot_2",
                "owners": ["M20", "M30"],
                "role": "Stiff Rosenbrock order-5 homogeneous baseline (won nonlinear/nonnormal; sole stiff N=64 passer at 6.322e-9).",
            },
            {
                "name": "AAA",
                "kind": "serial_homogeneous_control",
                "recipe_id": serial_by_short["AAA"]["recipe_id"],
                "path": ["ARK43", "ARK43", "ARK43"],
                "reserved_slot": "budget6_slot_3",
                "owners": ["M20", "M30"],
                "role": "Partitioned IMEX-ARK order-4 homogeneous baseline.",
            },
            {
                "name": "protected JF RODAS5P",
                "kind": "protected_production_baseline",
                "source_commit": "033b0dd8c36e747c05ae2dcc43429e09ceedf8ac",
                "entrypoints": [
                    "vigilode::Rodas5p::solve",
                    "rodas5p_integrators::integrate_rodas5p_mf_fast_observed (P2 reuse)",
                ],
                "unpreconditioned_reuse_job": {"id": "reuse", "kind": "current"},
                "physical_diagonal_reuse_job_id": "e0135df1962556fa3d0ae4e1e1882cfb2611856b09c62277243d6a9a0baa12c7",
                "owners": ["M20", "M21", "M22", "M23", "M30", "M40"],
                "role": "Immutable protected denominator for G0, Mass, Krylov, and same-error work-precision gates.",
            },
            {
                "name": "Frg default",
                "kind": "native_frg_default_control",
                "native_struct": "rodas5p_integrators::FrgCurrentWConfig::default()",
                "parameters": {
                    "projection_dim": 8,
                    "min_projection_cosine": 0.2,
                    "max_basis_amplification": 500.0,
                    "transpose_adaptive_tol": True,
                    "stage_safety": 0.0005,
                    "poly_degree": 2,
                    "contraction_gate": 0.5,
                },
                "base_job": {"id": "default", "kind": "current"},
                "physical_diagonal_default_job_id": "349d722c3a0ef11525dbe6a90f6f7b9c74064e5d6275d526d50e0ad239773f00",
                "distinction_from_grammar_seed": "Native stage_safety=5.0e-4 differs from MUTATION_GRAMMARS.json seed stage_safety=5.0e-3.",
                "owners": ["M21", "M30"],
                "role": "Native default FRG CurrentW control for projection/polynomial/transpose ablations.",
            },
            {
                "name": "FrgCurrentW diagnostic candidate 002a8c19",
                "kind": "reserved_dev_diagnostic_candidate",
                "physical_job_id": EXPECTED_DIAG_CANDIDATE_ID,
                "base_grammar_recipe_id": cand_job["base"],
                "base_conditional_key": cand_base["conditional_key"],
                "group": "FrgCurrentW",
                "parameters": cand_job["params"],
                "physical_wrapper": {
                    "coordinate": cand_job["coordinate"],
                    "retain_physical_basis": cand_job["retain_physical_basis"],
                    "restart": cand_job["restart"],
                    "exact_exit": cand_job["exact_exit"],
                    "preconditioner": cand_job["preconditioner"],
                },
                "inactive_axes": cand_base["inactive_axes"],
                "selection_tie_count": diag_data["ties"],
                "owners": ["M21", "M30"],
                "role": (
                    "Post-hoc joint-min-JVP lexicographic SHA-256 tie-break among 1,458 ties on 24D s in {0,16}. "
                    "Reserved strictly as a development ablation target; NOT a general optimum, NOT G0 or timing proof."
                ),
            },
        ],
    }

    space_epistemology = {
        "exhaustive_finite_sweeps": [
            {
                "space": "7_grammar_families_MUTATION_GRAMMARS",
                "cardinality": 2823,
                "projected_cardinality_note": "1,440 unique conditional_keys for FrgCurrentW (1,728 tol-only; 2,160 poly-only) + 231 other = 1,671",
                "sharded": "16 deterministic shards (sum=2823, 0 overlap, 0 drop)",
                "completeness_claim": "Exhaustive ONLY over the discrete finite seed x axes Cartesian products declared in MUTATION_GRAMMARS.json.",
            },
            {
                "space": "G2_single_entry_rational_tableau_mutations",
                "cardinality": 186,
                "sharded": "single exact stream matching raw/g2.jsonl.gz",
                "completeness_claim": "Exhaustive ONLY over single-entry {base +/- 1/1000, 0} edits of binary64 RODAS5P raw-U (A, C, b_code, gamma).",
            },
            {
                "space": "serial_DRA3_equal_thirds_N_1_to_16",
                "cardinality": 27,
                "sharded": "exhaustive 27 x 4 cases x 5 grids = 540 rows at N in {1,2,4,8,16}",
                "completeness_claim": "Exhaustive over {D,R,A}^3 at N<=16 ONLY; NOT exhaustive at N in {32,64} where only 6/27 ran.",
            },
            {
                "space": "module_obligation_masks_space_py",
                "cardinality": 7315,
                "sharded": "16 deterministic shards (sum=7315, 0 overlap, 0 drop); 325/325 unordered pairs covered",
                "completeness_claim": (
                    "Exhaustive ONLY within each of the 11 contextual family powersets (7,296) plus 19 missing_bridge pair questions; "
                    "explicitly NOT the unconstrained 2^26 = 67,108,864 powerset (MATHHARNESS_KO.md#L9)."
                ),
            },
        ],
        "sampled_budgeted_and_infinite_spaces": [
            {
                "space": "serial_DRA3_N_32_64_refinement",
                "population_size": 27,
                "budget_executed": 6,
                "unrun_remaining": 21,
                "selection_bias": (
                    "Initial diversity-only budget-6 (selection.json) missed all 3 homogeneous controls (DDD/RRR/AAA) and "
                    "mixed optima (RDD/ADA); follow-up budget-6 (REFINED.json) was post-selected on noncommuting/nonlinear/nonnormal "
                    "dev cases. The 21 unrun paths remain strictly unjudged at N=32,64."
                ),
            },
            {
                "space": "FrgCurrentW_diagnostic_candidate_002a8c19",
                "population_size": 15636,
                "budget_executed": 4,
                "unrun_remaining": 15632,
                "selection_bias": (
                    "Post-hoc selection minimizing JVP on two 24D regular diagonal-coupled systems (s in {0,16}) with "
                    "lexicographic SHA tie-break across 1,458 ties; zero learning reward, zero generalization to G0/holdout."
                ),
            },
            {
                "space": "RDI_ARK43_blind_spot_probes",
                "population_size": "infinite_rational_tableau_manifold",
                "budget_executed": 4,
                "unrun_remaining": "unbounded",
                "selection_bias": "Targeted adversarial counterexample probes (delta=1/64) proving scalar-main blindness, not exhaustive search.",
            },
            {
                "space": "G2_multi_entry_and_continuous_Butcher_coefficients",
                "population_size": "infinite_continuous_manifold",
                "budget_executed": 186,
                "unrun_remaining": "unbounded",
                "selection_bias": "Single-entry delta=1/1000 grid cannot discover coupled multi-entry order-preserving manifolds; M20 must explore nullspace of order constraints.",
            },
            {
                "space": "unconstrained_2_pow_26_module_subsets",
                "population_size": 67108864,
                "budget_executed": 7315,
                "unrun_remaining": 67101549,
                "selection_bias": "Restricted to 11 domain-coherent family powersets + 19 missing pairs; global optimality over arbitrary 2^26 subsets is forbidden.",
            },
        ],
        "execution_budgets": {
            "search_select_budget_bounds": {"min": 1, "max": 24, "default_small_budget": 6, "reserved_control_slots": 3},
            "per_shard_timeout_seconds": 150,
            "single_thread_timing_isolation": True,
            "dev_node_attempt_cap": 3,
            "holdout_budget": 0,
            "oq6_locked": True,
        },
    }

    # Clean execution queues per downstream owner (M20, M21, M22, M23)
    queues: dict[str, dict[str, Any]] = {}
    for owner in ("M20", "M21", "M22", "M23"):
        ow_grammars = [g for g in grammars if g["downstream_owner"] == owner]
        ow_masks = [m for m in masks if m["downstream_owner"] == owner]

        pending_mask_ids = [m["id"] for m in ow_masks if m["initial_status"] == "PENDING"]
        native_mask_ids = [m["id"] for m in ow_masks if m["initial_status"] == "NATIVE_TESTED"]
        unbound_mask_count = sum(1 for m in ow_masks if m["initial_status"] == "UNBOUND")
        rejected_mask_count = sum(1 for m in ow_masks if m["initial_status"] == "TYPE_REJECTED")

        pending_grammar_ids = [g["recipe_id"] for g in ow_grammars if g["initial_status"] == "PENDING"]
        native_grammar_ids = [g["recipe_id"] for g in ow_grammars if g["initial_status"] == "NATIVE_TESTED"]
        unbound_grammar_count = sum(1 for g in ow_grammars if g["initial_status"] == "UNBOUND")

        q: dict[str, Any] = {
            "owner": owner,
            "grammar_queue": {
                "total": len(ow_grammars),
                "by_family": dict(sorted(Counter(g["group"] for g in ow_grammars).items())),
                "initial_7_state_counts": finalize_seven_state_counter(
                    Counter(g["initial_status"] for g in ow_grammars)
                ),
                "pending_recipe_ids": pending_grammar_ids,
                "native_tested_count": len(native_grammar_ids),
                "unbound_count": unbound_grammar_count,
            },
            "mask_queue": {
                "total": len(ow_masks),
                "by_family": dict(sorted(Counter(m["family"] for m in ow_masks).items())),
                "initial_7_state_counts": finalize_seven_state_counter(
                    Counter(m["initial_status"] for m in ow_masks)
                ),
                "pending_mask_count": len(pending_mask_ids),
                "pending_mask_ids": pending_mask_ids,
                "native_tested_mask_ids": native_mask_ids,
                "unbound_mask_count": unbound_mask_count,
                "type_rejected_mask_count": rejected_mask_count,
            },
            "reserved_controls": [
                c["name"] for c in reserved_controls["controls"] if owner in c["owners"]
            ],
        }
        if owner == "M20":
            q["separate_streams"] = {
                "G2": {
                    "total": 186,
                    "pending_A76_ids": [t["id"] for t in streams["G2"]["scalar_exactJ_baseline_ties"]],
                    "numerical_failure_count": 183,
                },
                "RDI": {
                    "baseline_id": streams["RDI"]["baseline"]["recipe_id"],
                    "mandatory_regression_counterexample_ids": [
                        c["recipe_id"] for c in streams["RDI"]["counterexamples"]
                    ],
                },
                "serial_DRA3": {
                    "total": 27,
                    "previously_run_n32_64": streams["serial_DRA3"]["n_32_64_refinement"]["previously_run_paths"],
                    "pending_n32_64_paths": streams["serial_DRA3"]["n_32_64_refinement"]["unrun_paths"],
                },
            }
            q["mandate"] = (
                "Internal algorithm mutations: raw-U vs canonical-K units, colored-tree order conditions, "
                "noncommuting/nonautonomous/mass-index1 verification, embedded/dense separate probes, "
                "ROS-IMEX transpose_stage_budget binding/refutation, G2 A[7][6] falsification, 4 RDI regression "
                "locks, and 21 unrun {D,R,A}^3 N=32,64 paths."
            )
        elif owner == "M21":
            q["mandate"] = (
                "Matrix-free linear systems: FrgCurrentW (1,440 projected / 2,592 raw + candidate 002a8c19 + Frg default), "
                "G1 (9 pending + 15 unbound) x G3 (12 native + 84 unbound), physical right-preconditioning, "
                "projection/polynomial/transpose/restart ablations with live counters and true W residual authority."
            )
        elif owner == "M22":
            q["mandate"] = (
                "Structured & mathematical variants: 69 pending masks (mol_separable, spatial_adjoint, chart_packet, "
                "coupled_trace, dae_mol, generic_jvp M06/M08) + explicit consumer wiring or incompatibility proofs "
                "for 5,070 unbound structural masks (M06/M07/M08/M13/M15/M16/M18-M21 bridges) with independent references."
            )
        elif owner == "M23":
            q["mandate"] = (
                "Output, API & policy routing: A1 (12 pending), A2 (2 pending + 14 unbound), FrgImexPencilTx "
                "(81 unbound parameterized axes vs hardcoded A3 router), 4 pending masks (including [M14,M24] under "
                "vigilode-hybrid --features native), 516 unbound hybrid/event masks, and 515 M24 domain refusals."
            )
        queues[owner] = q

    # Sanity check disjoint queue sums
    assert sum(queues[o]["grammar_queue"]["total"] for o in queues) == 2823
    assert sum(queues[o]["mask_queue"]["total"] for o in queues) == 7315

    return reserved_controls, space_epistemology, queues


# ---------------------------------------------------------------------------
# Main entrypoint
# ---------------------------------------------------------------------------

def run_enumeration(wt: Path, out_dir: Path) -> dict[str, Any]:
    dag_dir = wt / "research/vigilode_release/20261213_rc_production_dag"
    m00_bindings_path = wt / "research/vigilode_release/20261213_rc_dag_exec/nodes/M00/bindings.json"
    bindings = json.loads(read_bytes_safe(m00_bindings_path))

    # 1. Enumerate & verify all 7 grammars (2,823)
    grammars, grammar_summary = enumerate_and_verify_grammars(wt)

    # 2. Verify separate mutation streams (G2 186, RDI 4+1, Serial 27)
    streams = verify_separate_streams(wt)

    # 3. Enumerate & verify all 7,315 module masks
    masks, mask_summary = enumerate_and_verify_masks(wt, bindings)

    # 4. Build reserved controls, space epistemology, and M20-M23 execution queues
    reserved_controls, space_epistemology, queues = build_controls_budgets_and_queues(
        wt, grammars, masks, streams
    )

    # 5. Write bitwise-deterministic compressed shard manifests
    out_dir.mkdir(parents=True, exist_ok=True)

    grammar_sorted = sorted(grammars, key=lambda r: (r["shard"], r["group"], r["recipe_id"]))
    grammar_jsonl = b"".join(canonical_bytes(r) + b"\n" for r in grammar_sorted)
    grammar_raw_sha, grammar_gz_sha = write_deterministic_gzip(
        out_dir / "grammar_2823_shards.jsonl.gz", grammar_jsonl
    )

    masks_sorted = sorted(masks, key=lambda r: (r["shard"], r["family"], r["id"]))
    masks_jsonl = b"".join(canonical_bytes(r) + b"\n" for r in masks_sorted)
    masks_raw_sha, masks_gz_sha = write_deterministic_gzip(
        out_dir / "masks_7315_shards.jsonl.gz", masks_jsonl
    )

    # Collect input digests (exact 8 required inputs + supporting read-only pins)
    input_paths = {
        "tools/mathharness_vigilode/MUTATION_GRAMMARS.json": wt / "tools/mathharness_vigilode/MUTATION_GRAMMARS.json",
        "research/vigilode_release/20261213_rc_production_dag/space.py": dag_dir / "space.py",
        "research/vigilode_release/20261213_rc_production_dag/SPACE.json": dag_dir / "SPACE.json",
        "research/vigilode_release/20261213_rc_production_dag/MATHHARNESS_KO.md": dag_dir / "MATHHARNESS_KO.md",
        "research/vigilode_release/20261213_rc_production_dag/raw/grammar.jsonl.gz": dag_dir / "raw/grammar.jsonl.gz",
        "research/vigilode_release/20261213_rc_production_dag/raw/g2.jsonl.gz": dag_dir / "raw/g2.jsonl.gz",
        "research/vigilode_release/20261213_rc_production_dag/raw/rdi.json": dag_dir / "raw/rdi.json",
        "research/vigilode_release/20261213_rc_dag_exec/nodes/M00/bindings.json": m00_bindings_path,
        "research/vigilode_release/20261213_rc_production_dag/raw/coefficients.json": dag_dir / "raw/coefficients.json",
        "research/vigilode_release/20261213_rc_production_dag/raw/selection.json": dag_dir / "raw/selection.json",
        "research/vigilode_release/20261213_rc_production_dag/RESEARCH.json": dag_dir / "RESEARCH.json",
        "research/vigilode_release/20261213_rc_production_dag/REFINED.json": dag_dir / "REFINED.json",
        "research/vigilode_release/20261213_rc_production_dag/DIAGNOSTIC.json": dag_dir / "DIAGNOSTIC.json",
    }
    input_digests = {k: sha256_file(p) for k, p in sorted(input_paths.items())}

    universe = {
        "schema": "vigilode.rc.dag_exec.m10_universe.v1",
        "node": "M10",
        "title": "조합 생성기 검정",
        "base_commit": bindings["base_commit"],
        "crates_tree": bindings["crates_tree"],
        "governance": {
            "release_posture": "0.3.0-exp.2 HOLD",
            "oq6_locked": True,
            "holdout_or_confirmatory_paths_accessed": 0,
            "production_default_changed": False,
            "g0_or_speedup_claimed": False,
        },
        "seven_state_taxonomy": list(SEVEN_STATES),
        "input_digests": input_digests,
        "manifests": {
            "grammar_2823_shards.jsonl.gz": {
                "rows": 2823,
                "shards": NUM_SHARDS,
                "raw_jsonl_sha256": grammar_raw_sha,
                "gz_sha256": grammar_gz_sha,
            },
            "masks_7315_shards.jsonl.gz": {
                "rows": 7315,
                "shards": NUM_SHARDS,
                "raw_jsonl_sha256": masks_raw_sha,
                "gz_sha256": masks_gz_sha,
            },
        },
        "grammar_families_2823": grammar_summary,
        "separate_mutation_streams": streams,
        "module_masks_7315": mask_summary,
        "reserved_controls": reserved_controls,
        "space_epistemology_and_budgets": space_epistemology,
        "downstream_execution_queues": queues,
    }

    universe_bytes = (
        json.dumps(universe, indent=2, sort_keys=True, ensure_ascii=False, allow_nan=False) + "\n"
    ).encode("utf-8")
    (out_dir / "universe.json").write_bytes(universe_bytes)
    universe_sha = sha256_bytes(universe_bytes)

    return {
        "universe_sha256": universe_sha,
        "grammar_gz_sha256": grammar_gz_sha,
        "grammar_raw_sha256": grammar_raw_sha,
        "masks_gz_sha256": masks_gz_sha,
        "masks_raw_sha256": masks_raw_sha,
        "grammar_total": 2823,
        "masks_total": 7315,
        "stream_sha256": mask_summary["stream_sha256"],
        "grammar_states": grammar_summary["initial_7_state_counts"],
        "mask_states": mask_summary["initial_7_state_counts"],
        "mask_owners": mask_summary["by_downstream_owner"],
    }


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--wt", type=Path, default=WT_DEFAULT)
    ap.add_argument("--out-dir", type=Path, default=OUT_DEFAULT)
    args = ap.parse_args()
    receipt = run_enumeration(args.wt.resolve(), args.out_dir.resolve())
    print(json.dumps(receipt, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
