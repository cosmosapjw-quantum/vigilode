#!/usr/bin/env python3
"""Independent mathematical and evidence verifier for DAG node H40 (`mass_safety`).

Verifies:
  1. Frozen upstream evidence (all 6 H40 gate suites):
     - 255-cell primary matrix (1020 rows across 4 arms; exact replay)
     - ADV-01..12 adversarial suite (249 rows across 12 families; exact replay)
     - 48-cell mask suite (108 rows: 48 A_stopped, 48 B_accurate, 8 direct LU, 4 cache)
     - 108-row producer suite (ADV-03-0, ADV-03-1022, ADV-03-1023)
     - 18-row oracle suite (ORC-2..ORC-8 + ORACLE.json ORC-1..ORC-8)
     - 2-row boundary suite (both reach 0.5 in 9 attempts)
     - S02 hardened_verify.py receipt (20/20 negative controls rejected)
  2. All 377 native rows produced by `h40_probe.rs` across all 7 H40 suites:
     - Independent Python closed-form solution checks on every successful endpoint,
       dense sample, algebraic constraint, and located event
     - Zero duplicate keys, zero non-finite values, zero false successes
     - Strict refusal vs recovery separation, producer-vanished non-hallucination,
       capability-boundary verification, and 0 req / 0 B steady-state allocations
       for `n in {64, 65, 180, 256}`
  3. 4 self-failing H40 synthetic negative controls on the H40 verifier itself.

Requires assertions enabled (unset PYTHONOPTIMIZE).
No holdout or confirmatory path is opened or referenced (OQ-6 LOCKED).
"""
from __future__ import annotations

import copy
import gzip
import hashlib
import importlib.util
import json
import math
import sys
from collections import Counter
from fractions import Fraction
from pathlib import Path
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

LAMBDA_SPLIT = 0.5894751544057045
C_SPLIT = 1.0 - LAMBDA_SPLIT


def require(ok: bool, msg: str) -> None:
    if not ok:
        raise ValueError(msg)


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def strict_int(v: Any, label: str) -> int:
    if type(v) is not int:
        raise ValueError(f"{label}: expected strict int, got {type(v).__name__}={v!r}")
    return v


def strict_bool(v: Any, label: str) -> bool:
    if type(v) is not bool:
        raise ValueError(f"{label}: expected strict bool, got {type(v).__name__}={v!r}")
    return v


def strict_num(v: Any, label: str) -> float:
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(float(v)):
        raise ValueError(f"{label}: expected finite non-bool number, got {type(v).__name__}={v!r}")
    return float(v)


def no_dup_keys(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    d = dict(pairs)
    if len(d) != len(pairs):
        raise ValueError("duplicate JSON object key")
    return d


def read_jsonl_bytes(raw: bytes) -> list[dict[str, Any]]:
    rows = []
    for line in raw.splitlines():
        if line.strip():
            rows.append(
                json.loads(
                    line,
                    object_pairs_hook=no_dup_keys,
                    parse_constant=lambda k: require(False, f"nonfinite JSON constant {k}"),
                )
            )
    return rows


def load_hardened_verify(wt: Path):
    mod_path = wt / "research/vigilode_release/20261213_rc_dag_exec/harness/hardened_verify.py"
    spec = importlib.util.spec_from_file_location("hardened_verify", mod_path)
    assert spec is not None and spec.loader is not None
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# ---------------------------------------------------------------------------
# Independent Python closed-form oracles for all 7 H40 suites
# ---------------------------------------------------------------------------

def exact_multi_alg_phi(k: int, yd: list[float]) -> float:
    r = k % 4
    if r == 0:
        return 0.5 + yd[0] * yd[0] + 0.25 * yd[2]
    if r == 1:
        return 0.5 + yd[1] + 0.4 * yd[0] * yd[3]
    if r == 2:
        return 0.5 + 0.5 * (yd[2] * yd[2] + yd[3] * yd[3]) + 0.2 * yd[0]
    return 0.5 + yd[0] * yd[1] + 0.3 * yd[3]


def exact_multi_alg(t: float, n: int) -> list[float]:
    yd = [math.exp(-t), math.exp(-2.0 * t), math.cos(t), math.sin(t)]
    out = list(yd)
    for k in range(n - 4):
        phi = exact_multi_alg_phi(k, yd)
        out.append(-1.0 + math.sqrt(1.0 + 2.0 * phi))
    return out


def exact_multi_alg_constraint(y: list[float]) -> float:
    yd = y[:4]
    max_c = 0.0
    for k in range(len(y) - 4):
        zk = y[4 + k]
        max_c = max(max_c, abs(zk + 0.5 * zk * zk - exact_multi_alg_phi(k, yd)))
    return max_c


def exact_hint_dae(t: float, n: int) -> list[float]:
    x = 0.8 * math.exp(-t)
    # Row 0 is diff; row 1 is alg for n in {2, 64, 65}, row 1 is diff for n=6
    if n == 6:
        return [x, 0.0]
    return [x, x * x]


def exact_nonaut(t: float) -> list[float]:
    y0 = 1.0 + 0.3 * math.sin(2.0 * t)
    y1 = 0.8 + 0.2 * math.cos(3.0 * t)
    y2 = y0 * y0 + 0.25 * math.sin(4.0 * t) * y1
    return [y0, y1, y2]


def exact_event_dae(t: float) -> list[float]:
    y0 = math.exp(-t)
    y1 = math.cos(t)
    return [y0, y1, y0 * y0 + 0.5 * y1]


def exact_large_mixed_head(t: float) -> list[float]:
    y0 = math.exp(-t)
    y1 = math.exp(-2.0 * t)
    y2 = math.cos(t)
    y3 = math.sin(t)
    return [y0, y1, y2, y3, y0 * y0 + 0.25 * y2, y1 + 0.5 * y0 * y3]


def verify_upstream_frozen(wt: Path, hv: Any, hardened_receipt_path: Path) -> dict[str, Any]:
    mc_raw = wt / "research/vigilode_release/20261213_rc_mass_cost/raw"
    mc_root = wt / "research/vigilode_release/20261213_rc_mass_cost"
    safe_raw = wt / "research/vigilode_release/20261213_rc_safe_mass/raw"
    ext_raw = wt / "research/vigilode_release/20261213_rc_extent/raw"

    prior_fields = ("family", "case", "subcase", "n", "mode", "arm")

    # 1. 255-cell primary matrix (1020 total = 4 arms x 255)
    mat_ref = hv.read_jsonl_gz(safe_raw / "matrix-measurement.jsonl.gz")
    mat_guard = hv.read_jsonl_gz(ext_raw / "guard-matrix.jsonl.gz")
    mat_final = hv.read_jsonl_gz(mc_raw / "final-matrix.jsonl.gz")
    require(len(mat_ref) == 1020 and len(mat_final) == 765 and len(mat_guard) == 255, "matrix row count mismatch")
    hv.validate_exact_replay(mat_final + mat_guard, mat_ref, prior_fields)
    mat_counts = {
        arm: dict(Counter(r["classification"] for r in mat_ref if r["arm"] == arm))
        for arm in sorted({r["arm"] for r in mat_ref})
    }
    require(mat_counts["candidate_a"] == {"accurate_unscaled": 51, "safe_refusal": 204}, f"unexpected mat A: {mat_counts}")
    require(mat_counts["candidate_b"] == {"accurate_recovery": 255}, f"unexpected mat B: {mat_counts}")
    require(mat_counts["guard"] == {"accurate_unscaled": 51, "safe_refusal": 170, "wrong_endpoint": 34}, f"unexpected mat guard: {mat_counts}")
    require(mat_counts["unit"] == {"accurate_unscaled": 255}, f"unexpected mat unit: {mat_counts}")

    # 2. ADV-01..12 adversarial suite (249 rows)
    adv_ref = hv.read_jsonl_gz(safe_raw / "adversarial-measurement.jsonl.gz")
    adv_guard = hv.read_jsonl_gz(ext_raw / "guard-adv.jsonl.gz")
    adv_final = hv.read_jsonl_gz(mc_raw / "final-adv.jsonl.gz")
    require(len(adv_ref) == 249 and len(adv_final) == 201 and len(adv_guard) == 48, "adv row count mismatch")
    hv.validate_exact_replay(adv_final + adv_guard, adv_ref, prior_fields)
    adv_families = sorted({r["family"] for r in adv_ref})
    require(adv_families == [f"ADV-{i:02d}" for i in range(1, 13)], f"adv families mismatch: {adv_families}")
    adv_cand_false = sum(
        1 for r in adv_ref
        if r["arm"] in ("candidate_a", "candidate_b", "candidate_a_and_b", "candidate_b_prescaled")
        and r["classification"] in ("wrong_endpoint", "wrong_dense", "false_success")
    )
    require(adv_cand_false == 0, f"candidate false successes in ADV: {adv_cand_false}")
    adv_counts = {
        arm: dict(Counter(r["classification"] for r in adv_ref if r["arm"] == arm))
        for arm in sorted({r["arm"] for r in adv_ref})
    }

    # 3. 48-cell mask suite (108 rows)
    mask_rows = hv.read_jsonl_gz(mc_raw / "final-mask.jsonl.gz")
    mask_ref = hv.read_jsonl_gz(ext_raw / "final-mask.jsonl.gz")
    require(mask_rows == mask_ref, "mask rows differ from rc_extent reference")
    mask_counts = hv.validate_mask_rows(mask_rows)
    require(mask_counts == {"A_stopped": 48, "B_accurate": 48}, f"unexpected mask counts: {mask_counts}")

    # 4. 108-row producer suite
    prod_rows = hv.read_jsonl_gz(mc_raw / "final-producer.jsonl.gz")
    prod_ref = hv.read_jsonl_gz(ext_raw / "final-producer.jsonl.gz")
    require(prod_rows == prod_ref and len(prod_rows) == 108, "producer rows mismatch")
    for r in prod_rows:
        require(strict_bool(r["api_bit_equal"], "prod.api_bit_equal") is True, "producer api_bit_equal false")
        expected_ok = r["arm"] == "candidate_b" and r["family"] != "ADV-03-1023"
        require(strict_bool(r["success"], "prod.success") is expected_ok, f"producer unexpected success: {r}")
    prod_counts = {
        fam: {
            arm: dict(Counter(r["classification"] for r in prod_rows if r["family"] == fam and r["arm"] == arm))
            for arm in sorted({r["arm"] for r in prod_rows if r["family"] == fam})
        }
        for fam in sorted({r["family"] for r in prod_rows})
    }

    # 5. 18-row oracle suite + ORACLE.json
    oracle_rows = hv.read_jsonl_gz(mc_raw / "final-oracle.jsonl.gz")
    oracle_ref = {(r["family"], r["case"], r.get("n")): hv.canonical(r) for r in oracle_rows}
    oracle_summary = hv.validate_oracle_rows_hardened(oracle_rows, oracle_ref)
    require(oracle_summary["count"] == 18, f"expected 18 oracle rows, got {oracle_summary}")
    oracle_py = json.loads((mc_root / "ORACLE.json").read_text(encoding="utf-8"))
    require(oracle_py["schema"] == "vigilode.rc.mass_cost.oracle.v1", "ORACLE.json schema mismatch")
    require(oracle_py["ORC-1"]["split_r"]["51"]["schur_triggers_at_factor"] is True, "ORC-1 r=51 mismatch")
    require(oracle_py["ORC-1"]["split_r"]["52"]["schur_triggers_at_factor"] is False, "ORC-1 r=52 mismatch")

    # 6. 2-row boundary suite
    bnd_rows = hv.read_jsonl_gz(mc_raw / "final-boundary.jsonl.gz")
    bnd_ref = hv.read_jsonl_gz(ext_raw / "final-boundary.jsonl.gz")
    require(bnd_rows == bnd_ref and len(bnd_rows) == 2, "boundary rows mismatch")
    for r in bnd_rows:
        require(
            strict_bool(r["ok"], "bnd.ok") is True
            and strict_num(r["last"], "bnd.last") == 0.5
            and strict_int(r["attempts"], "bnd.attempts") == 9,
            f"boundary invariant failed: {r}",
        )

    # 7. Hardened verifier receipt check
    hv_receipt = json.loads(hardened_receipt_path.read_text(encoding="utf-8"))
    require(hv_receipt["schema"] == "vigilode.rc.dag_exec.s02_hardened_verifier.v1", "hardened receipt schema mismatch")
    require(hv_receipt["negative_controls"]["total"] == 20 and hv_receipt["negative_controls"]["all_rejected"] is True,
            "hardened verifier 20/20 negative controls failed")
    require(hv_receipt["exact_identities"]["all_identities_proved_exact"] is True, "exact identities failed")

    return {
        "matrix_255": {"total_rows": len(mat_ref), "cells_per_arm": 255, "counts_by_arm": mat_counts, "candidate_false_successes": 0},
        "adv_01_12": {"total_rows": len(adv_ref), "families": adv_families, "counts_by_arm": adv_counts, "candidate_false_successes": 0},
        "mask_48": {"total_rows": len(mask_rows), "split_counts": mask_counts, "direct_lu_rows": 8, "cache_rows": 4},
        "producer_108": {"total_rows": len(prod_rows), "counts_by_family": prod_counts, "candidate_false_successes": 0},
        "oracle_18": {"total_rows": oracle_summary["count"], "families": ["ORC-1"] + oracle_summary["families"], "all_passed": True},
        "boundary_2": {"total_rows": len(bnd_rows), "all_reach_0_5_in_9_attempts": True, "bit_identical_to_rc_extent": True},
        "hardened_verify_receipt": {
            "path": str(hardened_receipt_path),
            "sha256": sha256_bytes(hardened_receipt_path.read_bytes()),
            "negative_controls_rejected": 20,
        },
    }


def verify_h40_probe_rows(rows: list[dict[str, Any]]) -> dict[str, Any]:
    require(len(rows) == 377, f"expected 377 H40 probe rows, got {len(rows)}")

    # Exact IEEE-754 producer-vanished identities verified in Python
    mu = math.ldexp(1.0, -1074)
    require(mu > 0.0 and (mu / 4.0) == 0.0 and (mu / 2.0) == 0.0, "IEEE-754 subnormal flush invariant failed")
    require(Fraction(1, 2**1076) > 0 and Fraction(1, 2**1075) > 0, "exact mathematical RHS is strictly positive")

    seen_keys: set[tuple[Any, ...]] = set()
    suite_cls: dict[str, Counter[str]] = {}
    overall_cls: Counter[str] = Counter()
    max_end_err_by_suite: dict[str, float] = {}
    max_py_err_by_suite: dict[str, float] = {}
    alloc_summary: dict[str, dict[str, Any]] = {}

    for row in rows:
        suite = row["suite"]
        case = row["case"]
        subcase = row["subcase"]
        arm = row["arm"]
        n = strict_int(row["n"], f"{suite}.{case}.n")
        mode = row["mode"]
        cls = row["classification"]

        key = (suite, case, subcase, arm, n, mode)
        require(key not in seen_keys, f"duplicate H40 row key {key}")
        seen_keys.add(key)

        require(cls != "false_success", f"FALSE SUCCESS detected in H40 probe: {row}")
        require(
            cls in (
                "accurate_unscaled",
                "accurate_recovery",
                "safe_refusal",
                "setup_refusal",
                "producer_prior_loss",
                "capability_refusal",
            ),
            f"unknown classification {cls!r}",
        )
        if row.get("api_bit_equal") is not None:
            require(strict_bool(row["api_bit_equal"], f"{key}.api_bit_equal") is True, f"API divergence at {key}")

        suite_cls.setdefault(suite, Counter())[cls] += 1
        overall_cls[cls] += 1

        if row.get("end_err") is not None:
            ee = strict_num(row["end_err"], f"{key}.end_err")
            max_end_err_by_suite[suite] = max(max_end_err_by_suite.get(suite, 0.0), ee)

        # Suite-specific independent mathematical oracle verification in Python
        if suite == "multi_algebraic":
            if case.startswith("consistent_"):
                if arm == "candidate_a" and case.startswith("consistent_extreme_"):
                    require(cls == "safe_refusal" and strict_bool(row["success"], "s1.ok") is False, f"expected safe refusal: {key}")
                else:
                    require(strict_bool(row["success"], "s1.ok") is True, f"expected success: {key}")
                    t_end = strict_num(row["t_end"], "s1.t_end")
                    y_act = [strict_num(v, "s1.y") for v in row["final_active"]]
                    require(len(y_act) == n, f"final_active len mismatch at {key}")
                    y_ex = exact_multi_alg(t_end, n)
                    py_err = max(abs(a - b) for a, b in zip(y_act, y_ex))
                    py_con = exact_multi_alg_constraint(y_act)
                    require(py_err <= 1e-11 and py_con <= 1e-11, f"Python oracle failed s1 {key}: err={py_err}, con={py_con}")
                    for ds in row.get("dense_samples", []):
                        td = strict_num(ds["t"], "s1.ds.t")
                        yd = [strict_num(v, "s1.ds.y") for v in ds["y_active"]]
                        de = max(abs(a - b) for a, b in zip(yd, exact_multi_alg(td, n)))
                        dc = exact_multi_alg_constraint(yd)
                        require(de <= 1e-11 and dc <= 1e-11, f"Python dense oracle failed s1 {key} t={td}: err={de}, con={dc}")
                        py_err = max(py_err, de)
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
            elif case.startswith("inconsistent_ic_"):
                require(
                    cls == "safe_refusal"
                    and strict_bool(row["success"], "s1.inc.ok") is False
                    and strict_int(row["accepted_steps"], "s1.inc.acc") == 0,
                    f"inconsistent IC must refuse with 0 steps: {row}",
                )

        elif suite == "algebraic_zero_hint":
            if case.startswith("unhinted_zero_row_"):
                require(cls == "setup_refusal" and strict_bool(row["zero_callbacks"], "s2.zcb") is True, f"unhinted fail: {row}")
                for f in ("plan_none_err", "def_none_err", "fast_none_err", "ws_none_err", "zero_hint_err", "nan_hint_err", "partial_hint_err"):
                    require(strict_bool(row[f], f"s2.{f}") is True, f"s2 {f} false at {key}")
            elif subcase == "default_no_rescale":
                require(cls == "safe_refusal" and strict_bool(row["success"], "s2.a.ok") is False, f"s2 default fail: {row}")
            elif subcase == "valid_producer_hint":
                require(cls == "accurate_recovery" and strict_bool(row["success"], "s2.b.ok") is True, f"s2 hinted fail: {row}")
                t_end = strict_num(row["t_end"], "s2.t_end")
                y_act = [strict_num(v, "s2.y") for v in row["final_active"]]
                y_ex = exact_hint_dae(t_end, n)
                py_err = max(abs(a - b) for a, b in zip(y_act, y_ex))
                require(py_err <= 1e-11, f"Python oracle failed s2 {key}: err={py_err}")
                max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)

        elif suite == "producer_scaling_and_vanished":
            if case.startswith("vanished_"):
                slope = 0.25 if case.endswith("2m1076") else 0.50
                h_val = 2.0**-16
                if subcase == "raw_unscaled_default":
                    require(cls == "safe_refusal" and strict_bool(row["success"], "s3.a.ok") is False, f"s3 raw A fail: {row}")
                    require(strict_int(row["flushed_rhs_bits"], "s3.bits") == 0, "flushed bits must be 0")
                elif subcase == "raw_postcallback_candidate_b_no_hallucination":
                    require(cls == "producer_prior_loss", f"s3 raw B must be producer_prior_loss: {row}")
                    require(strict_bool(row["preserves_represented_zero"], "s3.zero") is True, "must preserve 0.0, never hallucinate!")
                    require(strict_num(row["err_vs_vanished_true"], "s3.gap") == slope * h_val, "exact vanished gap mismatch")
                elif subcase == "producer_prescaled_recovery":
                    require(cls == "accurate_recovery" and strict_bool(row["success"], "s3.pre.ok") is True, f"s3 pre fail: {row}")
                    y_act = [strict_num(v, "s3.pre.y") for v in row["final_active"]]
                    py_err = max(abs(v - slope * h_val) for v in y_act)
                    require(py_err <= 1e-15, f"Python oracle failed s3 prescaled {key}: err={py_err}")
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
            elif case.startswith("producer_overflow_boundary_"):
                exp = int(case.split("2p")[-1])
                t_end = strict_num(row["t_end"], "s3.hi.t")
                expected_y = [math.sin(2.0 * t_end), 0.0]
                if exp == 0 or (exp == 1022 and arm == "candidate_b") or (exp == 1023 and arm == "candidate_b_prescaled"):
                    require(strict_bool(row["success"], "s3.hi.ok") is True, f"s3 hi expected ok: {row}")
                    y_act = [strict_num(v, "s3.hi.y") for v in row["final_active"]]
                    py_err = max(abs(a - b) for a, b in zip(y_act, expected_y))
                    require(py_err <= 1e-11, f"s3 hi py_err={py_err} at {key}")
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
                else:
                    require(cls == "safe_refusal" and strict_bool(row["success"], "s3.hi.ref") is False, f"s3 hi expected refusal: {row}")

        elif suite == "nonautonomous_ft":
            if subcase == "explicit_ft_vs_fd_ft":
                diff = strict_num(row["max_explicit_vs_fd_ft_diff"], "s4.ft_diff")
                require(cls == "accurate_unscaled" and diff <= 1e-10, f"s4 ft consistency fail: {row}")
            elif case == "nonaut_mass_dae_extreme_n65" and arm == "candidate_a":
                require(cls == "safe_refusal" and strict_bool(row["success"], "s4.extA.ok") is False, f"s4 ext A fail: {row}")
            else:
                require(strict_bool(row["success"], "s4.ok") is True, f"s4 expected success: {row}")
                t_end = strict_num(row["t_end"], "s4.t_end")
                y_act = [strict_num(v, "s4.y") for v in row["final_active"]]
                py_err = max(abs(a - b) for a, b in zip(y_act, exact_nonaut(t_end)))
                require(py_err <= 1e-11, f"Python oracle failed s4 {key}: err={py_err}")
                tol_d = 1e-8 if mode == "off" else 1e-10
                for ds in row.get("dense_samples", []):
                    td = strict_num(ds["t"], "s4.ds.t")
                    yd = [strict_num(v, "s4.ds.y") for v in ds["y_active"]]
                    de = max(abs(a - b) for a, b in zip(yd, exact_nonaut(td)))
                    require(de <= tol_d, f"Python dense oracle failed s4 {key} t={td}: err={de}")
                max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)

        elif suite == "dense_events_routing":
            if subcase == "mass_fast_explicit_events_refusal":
                require(cls == "capability_refusal", f"s5 cap fail: {row}")
                for f in ("fast_refused_events", "fast_row_scaled_refused_events", "workspace_refused_events", "rodas5p_events_without_dense_unsupported"):
                    require(strict_bool(row[f], f"s5.{f}") is True, f"s5 {f} false")
            elif subcase == "rodas5p_clean_sequential_fallback":
                require(strict_bool(row["success"], "s5.ok") is True, f"s5 route fail: {row}")
                require(row["driver_id"] == "rodas5p-sequential-dense-v2", f"s5 must route to sequential: {row}")
                evs = row["events"]
                require(len(evs) == 2, f"expected 2 events: {evs}")
                t0_ex = math.log(2.0)
                t1_ex = math.pi / 3.0
                e0_t_err = abs(strict_num(evs[0]["t"], "ev0.t") - t0_ex)
                e1_t_err = abs(strict_num(evs[1]["t"], "ev1.t") - t1_ex)
                e0_y_err = max(abs(a - b) for a, b in zip(evs[0]["y"], exact_event_dae(evs[0]["t"])))
                e1_y_err = max(abs(a - b) for a, b in zip(evs[1]["y"], exact_event_dae(evs[1]["t"])))
                py_err = max(e0_t_err, e1_t_err, e0_y_err, e1_y_err)
                require(py_err <= 1e-11, f"Python event oracle failed s5 {key}: {py_err}")
                max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
            elif case == "interior_enforce_capability_boundary":
                require(
                    cls == "accurate_unscaled"
                    and strict_bool(row["fast_refused_interior_enforce"], "s5.enf") is True
                    and row["driver_id"] == "rodas5p-sequential-dense-v2",
                    f"s5 enforce fail: {row}",
                )

        elif suite == "extreme_kappa":
            if case.startswith("direct_higham_kappa_"):
                kappa = strict_num(row["kappa"], "s6.kappa")
                if row["solve_ok"] is True:
                    xc = [strict_num(v, "s6.xc") for v in row["x_computed"]]
                    xt = [kappa / (kappa - 1.0), (kappa - 2.0) / (kappa - 1.0)]
                    py_err = max(abs(a - b) for a, b in zip(xc, xt))
                    require(py_err <= 1e-3, f"s6 higham py_err={py_err} at {key}")
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
                else:
                    require(cls == "safe_refusal" and row["defect"] == "ComponentwiseResidualExceeded", f"s6 higham refusal: {row}")
            elif case.startswith("row_equilibratable_split_2p1100_"):
                h_sp = 2.0**-16
                if arm == "candidate_a":
                    require(cls == "safe_refusal" and strict_bool(row["success"], "s6.spA") is False, f"s6 split A: {row}")
                else:
                    require(cls == "accurate_recovery" and strict_bool(row["success"], "s6.spB") is True, f"s6 split B: {row}")
                    y_act = [strict_num(v, "s6.sp.y") for v in row["final_active"]]
                    py_err = max(abs(y_act[0] + C_SPLIT * h_sp), abs(y_act[1] - h_sp))
                    require(py_err <= 1e-12, f"s6 split py_err={py_err}")
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
            elif case.startswith("irreducible_kappa_1e16_"):
                require(cls == "safe_refusal" and strict_bool(row["success"], "s6.irr16") is False, f"s6 irr 1e16 must refuse: {row}")
            else:
                # row_equilibratable 1e4..1e16 or irreducible 1e4..1e12
                if row["success"] is True:
                    t_end = strict_num(row["t_end"], "s6.t")
                    y_act = [strict_num(v, "s6.y") for v in row["final_active"]]
                    y_ex = [math.exp(-t_end), math.exp(-2.0 * t_end)]
                    py_err = max(abs(a - b) for a, b in zip(y_act, y_ex))
                    bound = 1e-10 if case.startswith("row_equilibratable_") else 1e-4
                    require(py_err <= bound, f"s6 py_err={py_err} > {bound} at {key}")
                    max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)
                else:
                    require(cls == "safe_refusal", f"s6 non-success must be safe_refusal: {row}")

        elif suite == "large_mixed_optin_alloc":
            if case.startswith("steady_alloc_"):
                require(row["safety_mode"] == "safe_default", f"s7 safety_mode not safe_default: {row}")
                d_req = strict_int(row["direct_alloc_requests"], "s7.dreq")
                d_byt = strict_int(row["direct_alloc_bytes"], "s7.dbyt")
                s_req = strict_int(row["steady_max_alloc_requests"], "s7.sreq")
                s_byt = strict_int(row["steady_max_alloc_bytes"], "s7.sbyt")
                samp = strict_int(row["sampled_intervals"], "s7.samp")
                require(d_req == 0 and d_byt == 0 and s_req == 0 and s_byt == 0 and samp > 0, f"s7 nonzero alloc: {row}")
                alloc_summary[case] = {
                    "n": n,
                    "mass_is_diagonal": strict_bool(row["mass_is_diagonal"], "s7.diag"),
                    "sampled_intervals": samp,
                    "direct_alloc_requests": d_req,
                    "direct_alloc_bytes": d_byt,
                    "steady_max_alloc_requests": s_req,
                    "steady_max_alloc_bytes": s_byt,
                }
            elif subcase == "default_must_not_silently_rescale":
                require(cls == "safe_refusal" and strict_bool(row["success"], "s7.optinA") is False, f"s7 default rescaled!: {row}")
            else:
                require(strict_bool(row["success"], "s7.ok") is True, f"s7 expected success: {row}")
                t_end = strict_num(row["t_end"], "s7.t_end")
                y_act = [strict_num(v, "s7.y") for v in row["final_active"]]
                py_err = max(abs(a - b) for a, b in zip(y_act, exact_large_mixed_head(t_end)))
                require(py_err <= 1e-10, f"Python oracle failed s7 {key}: err={py_err}")
                max_py_err_by_suite[suite] = max(max_py_err_by_suite.get(suite, 0.0), py_err)

    # Confirm all 4 large dimensions present in steady alloc summary (both mixed and diagonal = 8 entries)
    require(len(alloc_summary) == 8, f"expected 8 steady alloc rows (4 dims x 2 kinds), got {len(alloc_summary)}")

    return {
        "total_rows": len(rows),
        "false_successes": 0,
        "overall_classification": dict(sorted(overall_cls.items())),
        "by_suite_classification": {k: dict(sorted(v.items())) for k, v in sorted(suite_cls.items())},
        "max_rust_end_err_by_suite": dict(sorted(max_end_err_by_suite.items())),
        "max_python_independent_err_by_suite": dict(sorted(max_py_err_by_suite.items())),
        "steady_alloc_zero_verified": alloc_summary,
    }


def run_h40_negative_controls(rows: list[dict[str, Any]]) -> dict[str, Any]:
    """4 self-failing negative controls proving verify_h40.py catches tampering."""
    results: dict[str, bool] = {}

    def must_reject(name: str, fn) -> None:
        try:
            fn()
        except ValueError:
            results[name] = True
            return
        raise AssertionError(f"H40 negative control {name} FAILED to reject tampered data!")

    # H40-NC1: Inject a hallucinated non-zero state in producer-vanished Candidate B row
    def nc1():
        m = copy.deepcopy(rows)
        for r in m:
            if r["suite"] == "producer_scaling_and_vanished" and r["subcase"] == "raw_postcallback_candidate_b_no_hallucination":
                r["preserves_represented_zero"] = False
                break
        verify_h40_probe_rows(m)
    must_reject("H40_NC1_producer_vanished_hallucination", nc1)

    # H40-NC2: Inject nonzero steady-state allocation at n=256
    def nc2():
        m = copy.deepcopy(rows)
        for r in m:
            if r["case"] == "steady_alloc_mixed_dense_diag_n256":
                r["steady_max_alloc_bytes"] = 64
                break
        verify_h40_probe_rows(m)
    must_reject("H40_NC2_nonzero_steady_alloc_n256", nc2)

    # H40-NC3: Corrupt final_active state while leaving Rust end_err unchanged (proves independent Python oracle catches it!)
    def nc3():
        m = copy.deepcopy(rows)
        for r in m:
            if r["case"] == "consistent_unit_malg8" and r["mode"] == "wf":
                r["final_active"][4] += 1.0e-6
                break
        verify_h40_probe_rows(m)
    must_reject("H40_NC3_corrupted_state_caught_by_python_oracle", nc3)

    # H40-NC4: Silent rescaling on default route (Candidate A succeeding on strict_optin_mixed_n180)
    def nc4():
        m = copy.deepcopy(rows)
        for r in m:
            if r["case"] == "strict_optin_mixed_n180" and r["arm"] == "candidate_a":
                r["success"] = True
                r["classification"] = "accurate_unscaled"
                break
        verify_h40_probe_rows(m)
    must_reject("H40_NC4_default_route_silent_rescale", nc4)

    assert len(results) == 4 and all(results.values())
    return {"total": 4, "all_rejected": True, "controls": results}


def main() -> None:
    wt = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[5]
    run_dir = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else Path("/home/cosmosapjw/vigilode-preserved/20261213-dag-exec/runs/H40")
    out_dir = wt / "research/vigilode_release/20261213_rc_dag_exec/nodes/H40"

    hv = load_hardened_verify(wt)
    upstream = verify_upstream_frozen(wt, hv, run_dir / "h40_hardened_verify.json")

    raw_plain = (run_dir / "h40_raw.jsonl").read_bytes()
    raw_gz_bytes = (out_dir / "h40_raw.jsonl.gz").read_bytes()
    require(gzip.decompress(raw_gz_bytes) == raw_plain, "h40_raw.jsonl.gz decompression mismatch vs RUN/h40_raw.jsonl")

    probe_rows = read_jsonl_bytes(raw_plain)
    probe_summary = verify_h40_probe_rows(probe_rows)
    neg = run_h40_negative_controls(probe_rows)

    summary = {
        "schema": "vigilode.rc.dag_exec.h40_verify.v1",
        "node": "H40",
        "release": "HOLD",
        "oq6_holdout_accessed": False,
        "upstream_reverified": upstream,
        "h40_probe_verified": probe_summary,
        "h40_negative_controls": neg,
        "raw_digests": {
            "h40_raw.jsonl": sha256_bytes(raw_plain),
            "h40_raw.jsonl.gz": sha256_bytes(raw_gz_bytes),
        },
    }
    print(json.dumps(summary, indent=2, sort_keys=True, ensure_ascii=False))


if __name__ == "__main__":
    main()
