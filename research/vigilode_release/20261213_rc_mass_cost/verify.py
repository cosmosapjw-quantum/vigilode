#!/usr/bin/env python3
"""Independent evidence verifier and self-failing negative controls for VIGILODE-RC-MASS-COST.

Audits:
  - Frozen upstream references (`20261213_rc_safe_mass`, `20261213_rc_extent`)
  - Replayed `final` accuracy suites: matrix (765+255=1020), adv (201+48=249),
    mask (108), producer (108), boundary (2), oracle (18)
  - Independent rational/high-precision oracle (`ORACLE.json`)
  - Controlled non-selected H0 ablation (`raw/ablation-fused-w.json`)
  - Instrumented 9-stage breakdown (`PROFILE_9STAGE.json`)
  - Un-instrumented 4-build Williams 12-block C8 panel (`raw/final-timing.jsonl.gz`,
    432 rows + witness SHA-256s + 0 req / 0 B direct & steady allocs)
  - 10 self-failing synthetic negative controls executed on every invocation.
"""

from __future__ import annotations

import copy
import gzip
import hashlib
import json
import math
from collections import Counter
from pathlib import Path
from statistics import median


if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

ROOT = Path(__file__).resolve().parent
RAW = ROOT / "raw"
SAFE_RAW = ROOT.parent / "20261213_rc_safe_mass/raw"
EXT_RAW = ROOT.parent / "20261213_rc_extent/raw"

WILLIAMS_4 = [
    [0, 1, 3, 2],
    [1, 2, 0, 3],
    [2, 3, 1, 0],
    [3, 0, 2, 1],
]
ARMS = ["guard", "safe_mass", "rc_extent", "final"]
SIZES = [64, 65, 180]


def strict_int(v: object, label: str) -> int:
    if type(v) is not int:
        raise ValueError(f"{label} must be strict int (not bool/float): got {type(v).__name__}={v!r}")
    return v


def strict_num(v: object, label: str) -> float:
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(float(v)):
        raise ValueError(f"{label} must be finite non-bool number: got {type(v).__name__}={v!r}")
    return float(v)


def strict_bool(v: object, label: str) -> bool:
    if type(v) is not bool:
        raise ValueError(f"{label} must be strict bool: got {type(v).__name__}={v!r}")
    return v


def no_dup_keys(pairs: list[tuple[str, object]]) -> dict:
    d = dict(pairs)
    if len(d) != len(pairs):
        raise ValueError("duplicate JSON object key")
    return d


def read_jsonl_gz(path: Path) -> list[dict]:
    data = gzip.decompress(path.read_bytes())
    return [json.loads(line, object_pairs_hook=no_dup_keys) for line in data.splitlines() if line.strip()]


def index_records(rs: list[dict], fields: tuple[str, ...]) -> dict[tuple, str]:
    out: dict[tuple, str] = {}
    for row in rs:
        key = tuple(row.get(k) for k in fields)
        # Reject bool masquerading as int in key dimensions
        if "n" in fields and row.get("n") is not None:
            strict_int(row.get("n"), "record.n")
        if key in out:
            raise ValueError(f"duplicate cell key {key}")
        out[key] = json.dumps(row, sort_keys=True, allow_nan=False)
    return out


def validate_exact_replay(current: list[dict], reference: list[dict], fields: tuple[str, ...]) -> None:
    if not current or len(current) != len(reference):
        raise ValueError(f"row count mismatch: {len(current)} != {len(reference)}")
    if index_records(current, fields) != index_records(reference, fields):
        raise ValueError("replayed cell set differs from frozen reference")


def validate_mask_rows(data: list[dict]) -> dict[str, int]:
    if len(data) != 108:
        raise ValueError(f"mask expected 108 rows, got {len(data)}")
    split = [r for r in data if r.get("case") == "split"]
    lu = [r for r in data if r.get("case") == "lu"]
    cache = [r for r in data if r.get("case") == "cache"]
    expected_split = {
        (a, n, k, m)
        for a in ("A", "B")
        for n in (3, 64, 65, 180)
        for k in (0, 51, 52, 100)
        for m in ("end", "off", "wf")
    }
    seen_split = set()
    for r in split:
        n = strict_int(r["n"], "mask.n")
        k = strict_int(r["r"], "mask.r")
        key = (r["arm"], n, k, r["mode"])
        if key in seen_split:
            raise ValueError(f"duplicate mask split cell {key}")
        seen_split.add(key)
        t = strict_num(r["t"], "mask.t")
        if r["arm"] == "A":
            if r["state"] != "stopped":
                raise ValueError(f"Candidate A false/unexpected state: {r}")
            if r["peak"] is not None or not (0.0 <= t < 2**-16):
                raise ValueError(f"stopped row has inconsistent t/peak: {r}")
        elif r["arm"] == "B":
            if r["state"] != "accurate":
                raise ValueError(f"Candidate B non-accurate row: {r}")
            peak = strict_num(r["peak"], "mask.peak")
            strict_num(r["y2"], "mask.y2")
            if t != 2**-16 or peak > 1e-12:
                raise ValueError(f"Candidate B accuracy bound violated: {r}")
        else:
            raise ValueError(f"unknown mask arm {r['arm']}")
    if seen_split != expected_split:
        raise ValueError("mask split cell set mismatch")
    if len(lu) != 8 or {(strict_int(r["n"], "lu.n"), strict_int(r["p"], "lu.p")) for r in lu} != {
        (n, p) for n in (3, 64, 65, 180) for p in (0, 100)
    }:
        raise ValueError("mask direct-LU cell set mismatch")
    for r in lu:
        if strict_bool(r["ok"], "lu.ok") is not False or strict_bool(r["reuse"], "lu.reuse") is not False:
            raise ValueError(f"direct-LU refusal/invalidation failed: {r}")
    if [strict_bool(r["ok"], "cache.ok") for r in cache] != [False, True, False, True]:
        raise ValueError(f"cache transition mismatch: {cache}")
    return dict(Counter(f"{r['arm']}_{r['state']}" for r in split))


def validate_witness_bytes(n: int, raw: bytes) -> str:
    if len(raw) % 8 != 0:
        raise ValueError(f"witness n={n} byte length not multiple of 8")
    words = len(raw) // 8
    if words < 129 * n or (words - 129 * n) % (n + 1) != 0:
        raise ValueError(f"witness n={n} invalid word count {words}")
    return hashlib.sha256(raw).hexdigest()


def validate_c8_panel(
    rows: list[dict],
    witness_map: dict[int, bytes],
    claimed_speed_target: bool | None = None,
) -> dict:
    if len(rows) != 432:
        raise ValueError(f"C8 expected 432 rows, got {len(rows)}")
    idx: dict[tuple[int, int, str, int], dict] = {}
    for r in rows:
        n = strict_int(r["n"], "c8.n")
        block = strict_int(r["block"], "c8.block")
        pos = strict_int(r["position"], "c8.position")
        rep = strict_int(r["rep"], "c8.rep")
        arm = r["arm"]
        if arm not in ARMS:
            raise ValueError(f"unknown C8 arm {arm}")
        expected_arm = ARMS[WILLIAMS_4[block % 4][pos]]
        if arm != expected_arm:
            raise ValueError(
                f"Williams Latin-square arm mismatch at block={block} pos={pos}: got {arm}, expected {expected_arm}"
            )
        key = (n, block, arm, rep)
        if key in idx:
            raise ValueError(f"duplicate C8 cell {key}")
        idx[key] = r

    expected_keys = {
        (n, b, a, rep) for n in SIZES for b in range(12) for a in ARMS for rep in range(3)
    }
    if set(idx.keys()) != expected_keys:
        raise ValueError("C8 cell set incomplete or extra keys present")

    per_dim: dict[str, dict] = {}
    for n in SIZES:
        group = [r for r in rows if r["n"] == n]
        expected_digest = validate_witness_bytes(n, witness_map[n])
        ref_counters = group[0]["counters"]
        ref_attempts = strict_int(group[0]["attempts"], "c8.attempts")
        for r in group:
            if r["witness"] != expected_digest:
                raise ValueError(f"witness digest mismatch at n={n} arm={r['arm']}")
            if r["counters"] != ref_counters or strict_int(r["attempts"], "c8.attempts") != ref_attempts:
                raise ValueError(f"counter/attempt drift at n={n} arm={r['arm']}")
            if strict_int(r["sampled_intervals"], "c8.sampled_intervals") <= 0:
                raise ValueError("sampled_intervals must be positive")
            for k in (
                "direct_alloc_requests",
                "direct_alloc_bytes",
                "steady_max_alloc_requests",
                "steady_max_alloc_bytes",
            ):
                if strict_int(r[k], f"c8.{k}") != 0:
                    raise ValueError(f"nonzero steady/direct allocation {k}={r[k]} at n={n} arm={r['arm']}")
            if strict_int(r["total_solve_ns"], "c8.total_solve_ns") <= 0:
                raise ValueError("non-positive total_solve_ns")
            strict_num(r["factor_ns_per_call"], "c8.factor_ns_per_call")
            strict_num(r["solve_ns_per_8stages"], "c8.solve_ns_per_8stages")

        def cell_medians(arm: str, field: str) -> list[float]:
            return [float(median(idx[(n, b, arm, rep)][field] for rep in range(3))) for b in range(12)]

        def paired_ratios(num_arm: str, den_arm: str, field: str = "total_solve_ns") -> dict:
            rr = [a / b for a, b in zip(cell_medians(num_arm, field), cell_medians(den_arm, field))]
            return {
                "median": float(median(rr)),
                "min": float(min(rr)),
                "max": float(max(rr)),
                "below_120": sum(x < 1.20 for x in rr),
                "below_one": sum(x < 1.0 for x in rr),
            }

        arms_out = {}
        for arm in ARMS:
            arms_out[arm] = {
                "total_solve_ns_median": float(median(cell_medians(arm, "total_solve_ns"))),
                "factor_ns_per_call_median": float(median(cell_medians(arm, "factor_ns_per_call"))),
                "solve_ns_per_8stages_median": float(median(cell_medians(arm, "solve_ns_per_8stages"))),
                "full_alloc_requests_median": float(median(cell_medians(arm, "full_alloc_requests"))),
                "full_alloc_bytes_median": float(median(cell_medians(arm, "full_alloc_bytes"))),
                "peak_rss_kb_median": float(median(cell_medians(arm, "peak_rss_kb"))),
                "direct_alloc_requests": 0,
                "direct_alloc_bytes": 0,
                "steady_max_alloc_requests": 0,
                "steady_max_alloc_bytes": 0,
            }
            for den in ("guard", "safe_mass", "rc_extent"):
                if arm != den:
                    arms_out[arm][f"over_{den}"] = paired_ratios(arm, den)
        per_dim[str(n)] = {
            "witness_sha256": expected_digest,
            "attempts": ref_attempts,
            "direct_factorizations": strict_int(ref_counters["direct_factorizations"], "counters.fac"),
            "direct_solve_calls": strict_int(ref_counters["direct_solve_calls"], "counters.sol"),
            "arms": arms_out,
        }

    actual_speed_target = all(per_dim[str(n)]["arms"]["final"]["over_guard"]["median"] < 1.20 for n in SIZES)
    if claimed_speed_target is not None and strict_bool(claimed_speed_target, "claimed_speed_target") != actual_speed_target:
        raise ValueError(
            f"disguised speed_target mismatch: claimed={claimed_speed_target} actual={actual_speed_target}"
        )
    return {"speed_target": actual_speed_target, "per_dim": per_dim}


def run_negative_controls(
    adv_ref: list[dict],
    mask_rows: list[dict],
    timing_rows: list[dict],
    witness_map: dict[int, bytes],
) -> dict[str, bool]:
    """Run 10 independent self-failing negative controls; every mutation MUST be rejected."""
    results: dict[str, bool] = {}

    def must_reject(name: str, fn) -> None:
        try:
            fn()
        except ValueError:
            results[name] = True
            return
        raise AssertionError(f"negative control {name} FAILED to reject mutated input!")

    adv_fields = ("family", "case", "subcase", "n", "mode", "arm")

    # NC-01: Duplicate cell
    def nc01():
        mut = copy.deepcopy(adv_ref)
        mut[0] = copy.deepcopy(mut[1])
        validate_exact_replay(mut, adv_ref, adv_fields)
    must_reject("NC01_duplicate_cell", nc01)

    # NC-02: Missing cell
    def nc02():
        mut = copy.deepcopy(adv_ref[:-1])
        validate_exact_replay(mut, adv_ref, adv_fields)
    must_reject("NC02_missing_cell", nc02)

    # NC-03: bool masquerading as int
    def nc03():
        mut = copy.deepcopy(timing_rows)
        mut[0]["direct_alloc_requests"] = False
        validate_c8_panel(mut, witness_map)
    must_reject("NC03_bool_as_int", nc03)

    # NC-04: Truncated witness trajectory/dense array
    def nc04():
        bad_w = dict(witness_map)
        bad_w[64] = witness_map[64][:-8]
        validate_c8_panel(timing_rows, bad_w)
    must_reject("NC04_truncated_witness", nc04)

    # NC-05: Same endpoint but corrupted interior trajectory sample
    def nc05():
        bad_w = dict(witness_map)
        buf = bytearray(witness_map[64])
        buf[64 * 8] ^= 0x01  # flip 1 bit in interior dense sample, leaving endpoint intact
        bad_w[64] = bytes(buf)
        validate_c8_panel(timing_rows, bad_w)
    must_reject("NC05_corrupted_interior_same_endpoint", nc05)

    # NC-06: Counter mismatch across arms
    def nc06():
        mut = copy.deepcopy(timing_rows)
        mut[0]["counters"]["direct_solve_calls"] += 1
        validate_c8_panel(mut, witness_map)
    must_reject("NC06_counter_mismatch", nc06)

    # NC-07: False success disguised as stopped in mask suite
    def nc07():
        mut = copy.deepcopy(mask_rows)
        for r in mut:
            if r.get("case") == "split" and r.get("arm") == "A":
                r["t"] = 2**-16
                break
        validate_mask_rows(mut)
    must_reject("NC07_false_success_disguised_as_stopped", nc07)

    # NC-08: Nonzero steady allocation
    def nc08():
        mut = copy.deepcopy(timing_rows)
        mut[10]["steady_max_alloc_bytes"] = 8
        validate_c8_panel(mut, witness_map)
    must_reject("NC08_nonzero_steady_alloc", nc08)

    # NC-09: Swapped Williams arm label violating Latin-square order
    def nc09():
        mut = copy.deepcopy(timing_rows)
        b0_pos0 = next(r for r in mut if r["n"] == 64 and r["block"] == 0 and r["position"] == 0 and r["rep"] == 0)
        b0_pos2 = next(r for r in mut if r["n"] == 64 and r["block"] == 0 and r["position"] == 2 and r["rep"] == 0)
        b0_pos0["arm"], b0_pos2["arm"] = b0_pos2["arm"], b0_pos0["arm"]
        validate_c8_panel(mut, witness_map)
    must_reject("NC09_swapped_williams_arm", nc09)

    # NC-10: Disguised speed_target=True when any ratio >= 1.20
    def nc10():
        mut = copy.deepcopy(timing_rows)
        # Ensure final is >= 1.20x guard in every block
        for r in mut:
            if r["arm"] == "final":
                r["total_solve_ns"] = r["total_solve_ns"] * 10
        validate_c8_panel(mut, witness_map, claimed_speed_target=True)
    must_reject("NC10_disguised_cost_target_miss", nc10)

    assert len(results) == 10 and all(results.values())
    return results


def main() -> None:
    # 1. Frozen matrix (1020) and adversarial (249) exact replay
    prior_fields = ("family", "case", "subcase", "n", "mode", "arm")
    mat_ref = read_jsonl_gz(SAFE_RAW / "matrix-measurement.jsonl.gz")
    mat_guard = read_jsonl_gz(EXT_RAW / "guard-matrix.jsonl.gz")
    mat_final = read_jsonl_gz(RAW / "final-matrix.jsonl.gz")
    assert len(mat_ref) == 1020 and len(mat_final) == 765 and len(mat_guard) == 255
    validate_exact_replay(mat_final + mat_guard, mat_ref, prior_fields)

    adv_ref = read_jsonl_gz(SAFE_RAW / "adversarial-measurement.jsonl.gz")
    adv_guard = read_jsonl_gz(EXT_RAW / "guard-adv.jsonl.gz")
    adv_final = read_jsonl_gz(RAW / "final-adv.jsonl.gz")
    assert len(adv_ref) == 249 and len(adv_final) == 201 and len(adv_guard) == 48
    validate_exact_replay(adv_final + adv_guard, adv_ref, prior_fields)

    def count_cls(rs: list[dict]) -> dict[str, dict[str, int]]:
        return {
            arm: dict(Counter(r["classification"] for r in rs if r["arm"] == arm))
            for arm in sorted({r["arm"] for r in rs})
        }

    # 2. Mask (108), Producer (108), Boundary (2)
    mask_rows = read_jsonl_gz(RAW / "final-mask.jsonl.gz")
    mask_ref = read_jsonl_gz(EXT_RAW / "final-mask.jsonl.gz")
    assert mask_rows == mask_ref
    mask_counts = validate_mask_rows(mask_rows)

    prod_rows = read_jsonl_gz(RAW / "final-producer.jsonl.gz")
    prod_ref = read_jsonl_gz(EXT_RAW / "final-producer.jsonl.gz")
    assert prod_rows == prod_ref and len(prod_rows) == 108
    for r in prod_rows:
        assert strict_bool(r["api_bit_equal"], "prod.api_bit_equal") is True
        expected_ok = r["arm"] == "candidate_b" and r["family"] != "ADV-03-1023"
        assert strict_bool(r["success"], "prod.success") is expected_ok

    bnd_rows = read_jsonl_gz(RAW / "final-boundary.jsonl.gz")
    bnd_ref = read_jsonl_gz(EXT_RAW / "final-boundary.jsonl.gz")
    assert bnd_rows == bnd_ref and len(bnd_rows) == 2
    assert all(
        strict_bool(r["ok"], "bnd.ok") is True
        and strict_num(r["last"], "bnd.last") == 0.5
        and strict_int(r["attempts"], "bnd.attempts") == 9
        for r in bnd_rows
    )

    # 3. New independent oracle (ORACLE.json + final-oracle.jsonl.gz)
    oracle_py = json.loads((ROOT / "ORACLE.json").read_text())
    assert oracle_py["schema"] == "vigilode.rc.mass_cost.oracle.v1"
    assert oracle_py["ORC-1"]["split_r"]["51"]["schur_triggers_at_factor"] is True
    assert oracle_py["ORC-1"]["split_r"]["52"]["schur_triggers_at_factor"] is False
    assert all(
        oracle_py["ORC-1"]["split_r"][k]["exact_rational_invariant_across_r"] is True
        for k in ("0", "51", "52", "100")
    )
    assert oracle_py["ORC-5"]["below_passes_exact"] is True
    assert oracle_py["ORC-5"]["above_rejects_exact"] is True
    assert oracle_py["ORC-8"]["none_empty_none"] == [True, False, True]
    assert oracle_py["ORC-8"]["empty_none_empty"] == [False, True, False]
    oracle_rows = read_jsonl_gz(RAW / "final-oracle.jsonl.gz")
    assert len(oracle_rows) == 18
    assert all(strict_bool(r["ok"], "oracle.ok") is True for r in oracle_rows)
    oracle_families = sorted({r["family"] for r in oracle_rows})
    assert oracle_families == ["ORC-2", "ORC-3", "ORC-4", "ORC-5", "ORC-6", "ORC-7", "ORC-8"]

    # 4. Controlled H0 ablation (non-selected single-site fused_w)
    ablation_h0 = json.loads((RAW / "ablation-fused-w.json").read_text())
    assert ablation_h0["mask_rows"] == 108
    assert ablation_h0["mask_a_false_success"] == 0
    assert ablation_h0["mask_b_accurate"] == 48
    assert ablation_h0["boundary_rows"] == 2 and ablation_h0["boundary_all_9_attempts"] is True

    # 5. Instrumented 9-stage breakdown
    prof9 = json.loads((ROOT / "PROFILE_9STAGE.json").read_text())
    assert prof9["selection_rule"]["selected_dominant_site"] == "H1_residual_solve_in_place"
    for n_s in ("64", "65", "180"):
        assert prof9["before_after_comparison"][n_s]["solves_ne_8x_factors"] is True

    # 6. Four-build Williams 12-block C8 panel (432 runs)
    timing_rows = read_jsonl_gz(RAW / "final-timing.jsonl.gz")
    witness_map = {n: gzip.decompress((RAW / f"witness-{n}.bits.gz").read_bytes()) for n in SIZES}
    c8_verified = validate_c8_panel(timing_rows, witness_map)

    # 7. Self-failing negative controls (10 independent checks)
    neg_controls = run_negative_controls(adv_ref, mask_rows, timing_rows, witness_map)

    speed_target = c8_verified["speed_target"]
    verdict = (
        "RESEARCH_ACCEPT_COST_TARGET_MET_RELEASE_HOLD"
        if speed_target
        else "RESEARCH_ONLY_COST_TARGET_MISSED"
    )

    result = {
        "study": "VIGILODE-RC-MASS-COST-20261213",
        "base_rc_extent": "bcc65791b599f34635eb5f2356292f3ae06c9e79",
        "parent_safe_mass": "da25e5cd1074b33acbf15836cc41cfa9618d7412",
        "guard_rc_rows": "928f9952aba9da27ef0e41bc6ecc7fecc5fb10a8",
        "selected_single_site": "H1_residual_solve_in_place",
        "non_selected_ablation": "H0_fused_w_only",
        "release": "HOLD",
        "verdict": verdict,
        "speed_target": speed_target,
        "speed_target_threshold": 1.20,
        "G0_relaxed": False,
        "holdout_opened": False,
        "raw_replay": {
            "matrix": count_cls(mat_ref),
            "adv": count_cls(adv_ref),
            "adv03": count_cls([r for r in adv_ref if r.get("family") == "ADV-03"]),
            "adv09": count_cls([r for r in adv_ref if r.get("family") == "ADV-09"]),
        },
        "mask": mask_counts,
        "producer": {
            f: count_cls([r for r in prod_rows if r["family"] == f])
            for f in sorted({r["family"] for r in prod_rows})
        },
        "boundary": {
            "rows": len(bnd_rows),
            "all_reach_0_5_in_9_attempts": True,
            "bit_identical_to_rc_extent": True,
        },
        "oracle": {
            "python_exact_schema": oracle_py["schema"],
            "python_exact_all_passed": True,
            "rust_probe_rows": len(oracle_rows),
            "families": ["ORC-1"] + oracle_families,
            "all_passed": True,
        },
        "ablation_h0_fused_w": {
            "mask_rows": ablation_h0["mask_rows"],
            "mask_a_false_success": ablation_h0["mask_a_false_success"],
            "mask_b_accurate": ablation_h0["mask_b_accurate"],
            "boundary_all_9_attempts": ablation_h0["boundary_all_9_attempts"],
            "diagnostic_total_solve_ns_median": {
                k: v["total_solve_ns_median"] for k, v in ablation_h0["per_dim"].items()
            },
        },
        "profile_9stage_summary": {
            "baseline_selection_rule": prof9["selection_rule"],
            "before_after_comparison": prof9["before_after_comparison"],
            "after_h1_next_dominant_site": prof9["after_h1_final"]["selection_rule"],
        },
        "c8_williams_4arm": c8_verified["per_dim"],
        "negative_controls": {
            "count": len(neg_controls),
            "all_rejected": all(neg_controls.values()),
            "checks": neg_controls,
        },
    }
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
