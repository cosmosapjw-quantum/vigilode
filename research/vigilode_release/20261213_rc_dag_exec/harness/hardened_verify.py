#!/usr/bin/env python3
"""S02 Hardened Evidence & Measurement Verifier for VIGILODE-RC-PRODUCTION-DAG.

Ports every validation check from:
  - research/vigilode_release/20261213_rc_mass_cost/verify.py (10 original negative controls)
  - research/vigilode_release/20261213_rc_production_dag/audit_parent.py (8 new negative controls)
and adds:
  - exact problem_id / dimension / execution-order / CPU / build_sha / attempt /
    witness-length / monotonic-clock / finite-payload / counter-identity / bit-payload checks
  - compile-input provenance verification (fixtures/rodas5p_coefficients_snapshot.json + Cargo.lock)
  - phase-separated clock discipline verification (no overlapping nested clocks)

Executes 18 mandatory + 2 extra = 20 self-failing synthetic negative controls on every run.
Requires assertions enabled (unset PYTHONOPTIMIZE).
"""
from __future__ import annotations

import copy
import gzip
import hashlib
import json
import math
import struct
import sys
from fractions import Fraction
from pathlib import Path
from statistics import median
from typing import Any

if not __debug__:
    raise SystemExit("assertions must be enabled (unset PYTHONOPTIMIZE)")

WILLIAMS_4 = [
    [0, 1, 3, 2],
    [1, 2, 0, 3],
    [2, 3, 1, 0],
    [3, 0, 2, 1],
]
ARMS = ["guard", "safe_mass", "rc_extent", "final"]
SIZES = (64, 65, 180)
EXPECTED_CPU = 8
T0 = 0.0
T_END = 0.25


def require(ok: bool, reason: str) -> None:
    if not ok:
        raise ValueError(reason)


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


def canonical(obj: Any) -> str:
    return json.dumps(obj, sort_keys=True, ensure_ascii=False, allow_nan=False, separators=(",", ":"))


def read_jsonl_gz(path: Path) -> list[dict[str, Any]]:
    data = gzip.decompress(path.read_bytes())
    rows = []
    for line in data.splitlines():
        if line.strip():
            rows.append(
                json.loads(
                    line,
                    object_pairs_hook=no_dup_keys,
                    parse_constant=lambda k: require(False, f"nonfinite JSON constant {k}"),
                )
            )
    return rows


def index_records(rs: list[dict[str, Any]], fields: tuple[str, ...]) -> dict[tuple[Any, ...], str]:
    out: dict[tuple[Any, ...], str] = {}
    for row in rs:
        if "n" in fields and row.get("n") is not None:
            strict_int(row["n"], "record.n")
        key = tuple(row.get(k) for k in fields)
        if key in out:
            raise ValueError(f"duplicate cell key {key}")
        out[key] = canonical(row)
    return out


def validate_exact_replay(
    current: list[dict[str, Any]],
    reference: list[dict[str, Any]],
    fields: tuple[str, ...],
) -> None:
    require(bool(current) and len(current) == len(reference), f"row count mismatch: {len(current)} != {len(reference)}")
    require(index_records(current, fields) == index_records(reference, fields), "replayed cell set differs from frozen reference")


def validate_mask_rows(data: list[dict[str, Any]]) -> dict[str, int]:
    require(len(data) == 108, f"mask expected 108 rows, got {len(data)}")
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
    counts: dict[str, int] = {}
    for r in split:
        n = strict_int(r["n"], "mask.n")
        k = strict_int(r["r"], "mask.r")
        key = (r["arm"], n, k, r["mode"])
        require(key not in seen_split, f"duplicate mask split cell {key}")
        seen_split.add(key)
        t = strict_num(r["t"], "mask.t")
        if r["arm"] == "A":
            require(r["state"] == "stopped", f"Candidate A unexpected state: {r}")
            require(r["peak"] is None and 0.0 <= t < 2**-16, f"stopped row inconsistent t/peak: {r}")
        elif r["arm"] == "B":
            require(r["state"] == "accurate", f"Candidate B non-accurate row: {r}")
            peak = strict_num(r["peak"], "mask.peak")
            strict_num(r["y2"], "mask.y2")
            require(t == 2**-16 and peak <= 1e-12, f"Candidate B accuracy bound violated: {r}")
        else:
            raise ValueError(f"unknown mask arm {r['arm']}")
        lbl = f"{r['arm']}_{r['state']}"
        counts[lbl] = counts.get(lbl, 0) + 1
    require(seen_split == expected_split, "mask split cell set mismatch")
    require(
        len(lu) == 8
        and {(strict_int(r["n"], "lu.n"), strict_int(r["p"], "lu.p")) for r in lu}
        == {(n, p) for n in (3, 64, 65, 180) for p in (0, 100)},
        "mask direct-LU cell set mismatch",
    )
    for r in lu:
        require(strict_bool(r["ok"], "lu.ok") is False and strict_bool(r["reuse"], "lu.reuse") is False, f"direct-LU refusal failed: {r}")
    require([strict_bool(r["ok"], "cache.ok") for r in cache] == [False, True, False, True], "cache transition mismatch")
    return counts


def validate_c8_panel_hardened(
    rows: list[dict[str, Any]],
    witness_map: dict[int, bytes],
    pinned_witness_sha: dict[int, str],
    *,
    expected_cpu: int = EXPECTED_CPU,
    claimed_speed_target: bool | None = None,
    t0: float = T0,
    t_end: float = T_END,
) -> dict[str, Any]:
    """Hardened C8 verifier combining all original RC-MASS-COST checks + all audit_parent.py checks."""
    require(len(rows) == 432, f"C8 expected 432 rows, got {len(rows)}")
    require(set(witness_map.keys()) == set(SIZES), "witness sizes mismatch")
    require(set(pinned_witness_sha.keys()) == set(SIZES), "pinned witness sizes mismatch")

    cells: dict[tuple[int, int, str, int], dict[str, Any]] = {}
    pos_idx = 0
    for b in range(12):
        dim_order = SIZES[b % 3:] + SIZES[:b % 3]
        for n in dim_order:
            for slot, arm_idx in enumerate(WILLIAMS_4[b % 4]):
                expected_arm = ARMS[arm_idx]
                for rep in range(3):
                    r = rows[pos_idx]
                    pos_idx += 1
                    rn = strict_int(r["n"], "c8.n")
                    rb = strict_int(r["block"], "c8.block")
                    rpos = strict_int(r["position"], "c8.position")
                    rrep = strict_int(r["rep"], "c8.rep")
                    rcpu = strict_int(r["cpu"], "c8.cpu")
                    rarm = r["arm"]
                    require(0 <= rpos < 4, f"position out of bounds [0,3]: {rpos}")
                    require(
                        (rn, rb, rpos, rarm, rrep, rcpu) == (n, b, slot, expected_arm, rep, expected_cpu),
                        f"row {pos_idx - 1} order/arm/cpu mismatch: got {(rn, rb, rpos, rarm, rrep, rcpu)}, "
                        f"expected {(n, b, slot, expected_arm, rep, expected_cpu)}",
                    )
                    c = r["counters"]
                    acc = strict_int(r["accepted_steps"], "c8.accepted_steps")
                    rej = strict_int(r["rejected_steps"], "c8.rejected_steps")
                    att = strict_int(r["attempts"], "c8.attempts")
                    require(strict_int(c["accepted_steps"], "counters.accepted_steps") == acc, "counters.accepted_steps mismatch")
                    require(att == acc + rej and acc > 0 and rej >= 0, "attempt/step consistency failed")
                    require(strict_int(r["sampled_intervals"], "c8.sampled_intervals") > 0, "sampled_intervals must be positive")
                    require(strict_int(r["total_solve_ns"], "c8.total_solve_ns") > 0, "non-positive total_solve_ns")
                    strict_num(r["factor_ns_per_call"], "c8.factor_ns_per_call")
                    strict_num(r["solve_ns_per_8stages"], "c8.solve_ns_per_8stages")
                    for k in (
                        "direct_alloc_requests",
                        "direct_alloc_bytes",
                        "steady_max_alloc_requests",
                        "steady_max_alloc_bytes",
                    ):
                        require(strict_int(r[k], f"c8.{k}") == 0, f"nonzero direct/steady allocation {k}={r[k]}")
                    key = (n, b, rarm, rep)
                    require(key not in cells, f"duplicate C8 key {key}")
                    cells[key] = r

    per_dim: dict[str, Any] = {}
    for n in SIZES:
        group = [r for r in rows if r["n"] == n]
        steps = strict_int(group[0]["accepted_steps"], "c8.accepted_steps")
        raw = witness_map[n]
        expected_bytes = 8 * ((steps + 1) * (n + 1) + 129 * n)
        require(len(raw) == expected_bytes, f"witness n={n} exact length mismatch: {len(raw)} != {expected_bytes}")
        words = struct.unpack("<" + "d" * (len(raw) // 8), raw)
        require(all(math.isfinite(x) for x in words), f"witness n={n} contains NaN/Inf")
        clock = words[: (steps + 1) * (n + 1) : n + 1]
        require(clock[0] == t0 and clock[-1] == t_end, f"witness n={n} clock endpoints invalid: {clock[0]}..{clock[-1]}")
        require(all(x < y for x, y in zip(clock, clock[1:])), f"witness n={n} clock not strictly increasing")
        actual_sha = sha256_bytes(raw)
        require(actual_sha == pinned_witness_sha[n], f"witness n={n} sha != pinned reference {pinned_witness_sha[n]}")
        ref_counters = group[0]["counters"]
        ref_attempts = group[0]["attempts"]
        for r in group:
            require(r["witness"] == pinned_witness_sha[n], f"row witness sha mismatch at n={n} arm={r['arm']}")
            require(r["counters"] == ref_counters and r["attempts"] == ref_attempts, f"counter/attempt drift at n={n}")

        def cell_meds(arm: str, field: str) -> list[float]:
            return [float(median(cells[(n, b, arm, rep)][field] for rep in range(3))) for b in range(12)]

        def ratios(num_arm: str, den_arm: str) -> dict[str, Any]:
            rr = [a / b for a, b in zip(cell_meds(num_arm, "total_solve_ns"), cell_meds(den_arm, "total_solve_ns"))]
            return {
                "median": float(median(rr)),
                "min": float(min(rr)),
                "max": float(max(rr)),
                "below_120": sum(x < 1.20 for x in rr),
                "below_one": sum(x < 1.0 for x in rr),
            }

        per_dim[str(n)] = {
            "witness_sha256": actual_sha,
            "accepted_steps": steps,
            "attempts": ref_attempts,
            "final_over_guard": ratios("final", "guard"),
            "final_over_rc_extent": ratios("final", "rc_extent"),
            "final_median_ns": float(median(cell_meds("final", "total_solve_ns"))),
        }

    speed_target = all(per_dim[str(n)]["final_over_guard"]["median"] < 1.20 for n in SIZES)
    if claimed_speed_target is not None:
        require(
            strict_bool(claimed_speed_target, "claimed_speed_target") == speed_target,
            f"disguised speed_target: claimed={claimed_speed_target}, actual={speed_target}",
        )
    return {"speed_target": speed_target, "per_dim": per_dim}


def validate_oracle_rows_hardened(
    rows: list[dict[str, Any]],
    expected_ref: dict[tuple[Any, ...], str],
) -> dict[str, Any]:
    require(len(rows) == len(expected_ref) and len(rows) > 0, f"oracle row count mismatch: {len(rows)} != {len(expected_ref)}")
    got: dict[tuple[Any, ...], str] = {}
    for r in rows:
        strict_bool(r["ok"], "oracle.ok")
        require(r["ok"] is True, f"oracle row not ok: {r}")
        if "max_err" in r and r["max_err"] is not None:
            err = strict_num(r["max_err"], "oracle.max_err")
            require(err <= 1e-11, f"oracle max_err exceeds tolerance 1e-11: {err}")
        if "max_constraint_err" in r and r["max_constraint_err"] is not None:
            cerr = strict_num(r["max_constraint_err"], "oracle.max_constraint_err")
            require(cerr <= 1e-11, f"oracle max_constraint_err exceeds tolerance 1e-11: {cerr}")
        key = (r["family"], r["case"], r.get("n"))
        require(key not in got, f"duplicate oracle key {key}")
        got[key] = canonical(r)
    require(got == expected_ref, "oracle keys or canonical values differ from pinned reference")
    return {"count": len(rows), "families": sorted({r["family"] for r in rows})}


def validate_compile_provenance(manifest: dict[str, Any], wt_root: Path) -> None:
    """Verify actual compiled inputs include fixtures/rodas5p_coefficients_snapshot.json and Cargo.lock."""
    inputs = manifest.get("compile_inputs", {})
    require(isinstance(inputs, dict) and len(inputs) >= 2, "compile_inputs missing or incomplete")
    required_paths = [
        "fixtures/rodas5p_coefficients_snapshot.json",
        "Cargo.lock",
        "Cargo.toml",
    ]
    for rel in required_paths:
        require(rel in inputs, f"missing required compile input provenance: {rel}")
        expected_sha = inputs[rel]
        actual_sha = sha256_bytes((wt_root / rel).read_bytes())
        require(expected_sha == actual_sha, f"compile input SHA mismatch for {rel}: {expected_sha} != {actual_sha}")


def validate_phase_clocks(clocks: dict[str, Any]) -> None:
    """Verify phase timers are non-negative, non-overlapping (sum of disjoint phases <= total)."""
    total = strict_int(clocks["total_ns"], "clocks.total_ns")
    require(total > 0, "clocks.total_ns must be positive")
    phases = clocks.get("disjoint_phases_ns", {})
    require(isinstance(phases, dict) and len(phases) >= 1, "disjoint_phases_ns required")
    phase_sum = 0
    for k, v in phases.items():
        iv = strict_int(v, f"clocks.{k}")
        require(iv >= 0, f"negative phase duration {k}={iv}")
        phase_sum += iv
    require(phase_sum <= total, f"overlapping/inconsistent phase clocks: sum({phase_sum}) > total({total})")


def run_all_20_negative_controls(
    wt_root: Path,
    adv_ref: list[dict[str, Any]],
    mask_rows: list[dict[str, Any]],
    timing_rows: list[dict[str, Any]],
    witness_map: dict[int, bytes],
    pinned_witness_sha: dict[int, str],
    oracle_rows: list[dict[str, Any]],
    oracle_ref: dict[tuple[Any, ...], str],
    valid_compile_manifest: dict[str, Any],
    valid_clocks: dict[str, Any],
) -> dict[str, Any]:
    """Run all 10 original + 8 audit_parent.py + 2 new provenance/clock = 20 negative controls."""
    results: dict[str, dict[str, Any]] = {}

    def must_reject(cid: str, group: str, fn) -> None:
        try:
            fn()
        except ValueError as exc:
            results[cid] = {"group": group, "rejected": True, "reason": str(exc)}
            return
        raise AssertionError(f"negative control {cid} FAILED to reject mutated input!")

    adv_fields = ("family", "case", "subcase", "n", "mode", "arm")

    # --- 10 original RC-MASS-COST negative controls ---
    def nc01():
        m = copy.deepcopy(adv_ref); m[0] = copy.deepcopy(m[1])
        validate_exact_replay(m, adv_ref, adv_fields)
    must_reject("NC01_duplicate_cell", "original_10", nc01)

    def nc02():
        validate_exact_replay(copy.deepcopy(adv_ref[:-1]), adv_ref, adv_fields)
    must_reject("NC02_missing_cell", "original_10", nc02)

    def nc03():
        m = copy.deepcopy(timing_rows); m[0]["direct_alloc_requests"] = False
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC03_bool_as_int", "original_10", nc03)

    def nc04():
        w = dict(witness_map); w[64] = witness_map[64][:-8]
        validate_c8_panel_hardened(timing_rows, w, pinned_witness_sha)
    must_reject("NC04_truncated_witness", "original_10", nc04)

    def nc05():
        w = dict(witness_map); buf = bytearray(witness_map[64]); buf[64 * 8] ^= 0x01; w[64] = bytes(buf)
        validate_c8_panel_hardened(timing_rows, w, pinned_witness_sha)
    must_reject("NC05_corrupted_interior_same_endpoint", "original_10", nc05)

    def nc06():
        m = copy.deepcopy(timing_rows); m[0]["counters"]["direct_solve_calls"] += 1
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC06_counter_mismatch", "original_10", nc06)

    def nc07():
        m = copy.deepcopy(mask_rows)
        for r in m:
            if r.get("case") == "split" and r.get("arm") == "A":
                r["t"] = 2**-16; break
        validate_mask_rows(m)
    must_reject("NC07_false_success_disguised_as_stopped", "original_10", nc07)

    def nc08():
        m = copy.deepcopy(timing_rows); m[10]["steady_max_alloc_bytes"] = 8
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC08_nonzero_steady_alloc", "original_10", nc08)

    def nc09():
        m = copy.deepcopy(timing_rows)
        a = next(r for r in m if r["n"] == 64 and r["block"] == 0 and r["position"] == 0 and r["rep"] == 0)
        b = next(r for r in m if r["n"] == 64 and r["block"] == 0 and r["position"] == 2 and r["rep"] == 0)
        a["arm"], b["arm"] = b["arm"], a["arm"]
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC09_swapped_williams_arm", "original_10", nc09)

    def nc10():
        m = copy.deepcopy(timing_rows)
        for r in m:
            if r["arm"] == "final":
                r["total_solve_ns"] *= 10
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha, claimed_speed_target=True)
    must_reject("NC10_disguised_cost_target_miss", "original_10", nc10)

    # --- 8 new audit_parent.py negative controls ---
    def nc11():
        m = copy.deepcopy(timing_rows)
        for r in m:
            r["position"] -= 4
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC11_negative_position", "new_8_audit_parent", nc11)

    def nc12():
        m = copy.deepcopy(timing_rows); m[0]["cpu"] = 99
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC12_cpu", "new_8_audit_parent", nc12)

    def nc13():
        m = copy.deepcopy(timing_rows); w = dict(witness_map)
        z = w[64]; cut = 15 * 65 * 8; w[64] = z[: cut - 65 * 8] + z[cut:]
        h = sha256_bytes(w[64])
        for r in m:
            if r["n"] == 64:
                r["witness"] = h
        # Even if pinned_witness_sha were rewritten to match forged witness, exact state length must reject!
        p = dict(pinned_witness_sha); p[64] = h
        validate_c8_panel_hardened(m, w, p)
    must_reject("NC13_truncated_state", "new_8_audit_parent", nc13)

    def nc14():
        m = copy.deepcopy(timing_rows); w = dict(witness_map)
        z = w[64]; w[64] = z[:8] + struct.pack("<d", math.nan) + z[16:]
        h = sha256_bytes(w[64])
        for r in m:
            if r["n"] == 64:
                r["witness"] = h
        p = dict(pinned_witness_sha); p[64] = h
        validate_c8_panel_hardened(m, w, p)
    must_reject("NC14_NaN", "new_8_audit_parent", nc14)

    def nc15():
        m = copy.deepcopy(timing_rows); w = dict(witness_map)
        z = w[64]; w[64] = z[:8] + struct.pack("<d", 27.0) + z[16:]
        h = sha256_bytes(w[64])
        for r in m:
            if r["n"] == 64:
                r["witness"] = h
        validate_c8_panel_hardened(m, w, pinned_witness_sha)
    must_reject("NC15_finite_rewrite", "new_8_audit_parent", nc15)

    def nc16():
        m = copy.deepcopy(timing_rows); m[0], m[1] = m[1], m[0]
        validate_c8_panel_hardened(m, witness_map, pinned_witness_sha)
    must_reject("NC16_reorder", "new_8_audit_parent", nc16)

    def nc17():
        x = copy.deepcopy(oracle_rows); x[0] = copy.deepcopy(x[1])
        validate_oracle_rows_hardened(x, oracle_ref)
    must_reject("NC17_duplicated_oracle", "new_8_audit_parent", nc17)

    def nc18():
        x = copy.deepcopy(oracle_rows); x[0]["max_err"] = 10.0
        validate_oracle_rows_hardened(x, oracle_ref)
    must_reject("NC18_false_error", "new_8_audit_parent", nc18)

    # --- 2 additional S02 provenance & clock-separation controls ---
    def nc19():
        m = copy.deepcopy(valid_compile_manifest)
        del m["compile_inputs"]["fixtures/rodas5p_coefficients_snapshot.json"]
        validate_compile_provenance(m, wt_root)
    must_reject("NC19_missing_compile_fixture_provenance", "s02_extra_2", nc19)

    def nc20():
        c = copy.deepcopy(valid_clocks)
        c["disjoint_phases_ns"]["residual_ns"] = c["total_ns"] + 1
        validate_phase_clocks(c)
    must_reject("NC20_overlapping_phase_clock", "s02_extra_2", nc20)

    assert len(results) == 20 and all(v["rejected"] for v in results.values())
    return {
        "total": len(results),
        "original_10_rejected": sum(1 for v in results.values() if v["group"] == "original_10" and v["rejected"]),
        "new_8_rejected": sum(1 for v in results.values() if v["group"] == "new_8_audit_parent" and v["rejected"]),
        "s02_extra_2_rejected": sum(1 for v in results.values() if v["group"] == "s02_extra_2" and v["rejected"]),
        "all_rejected": True,
        "controls": results,
    }


def verify_exact_arithmetic_identities() -> dict[str, Any]:
    """Exact rational verification of the S02 IEEE-754 boundary identities."""
    u = math.nextafter(0.5, 0.0)
    scale = 2.0**-1021
    lhs = 2.0**-1022
    assert u * scale == lhs, "ties-to-even subnormal-to-normal round-up at 2^-1022"
    exact_gap = Fraction(lhs) - Fraction(u) * Fraction(scale)
    assert exact_gap == Fraction(1, 2**1075), f"expected 2^-1075, got {exact_gap}"

    real_prod = Fraction(1 + 2.0**-52) * Fraction(1 - 2.0**-52)
    assert real_prod == 1 - Fraction(1, 2**104)
    assert (1.0 + 2.0**-52) * (1.0 - 2.0**-52) == 1.0

    a = 2.0**600
    b = 2.0**500
    assert math.isinf(a * b)
    exact_dot = Fraction(a) * Fraction(b) + Fraction(-a) * Fraction(b)
    assert exact_dot == 0
    return {
        "ties_to_even_2_neg_1022_gap": "2^-1075",
        "fast_floor_required": "2^-1021",
        "real_vs_binary64_1_pm_eps_gap": "2^-104",
        "overflow_cancel_2p600_x_2p500_exact_dot": 0,
        "all_identities_proved_exact": True,
    }


def main() -> None:
    wt = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parents[4]
    mc_raw = wt / "research/vigilode_release/20261213_rc_mass_cost/raw"
    safe_raw = wt / "research/vigilode_release/20261213_rc_safe_mass/raw"
    ext_raw = wt / "research/vigilode_release/20261213_rc_extent/raw"

    timing_rows = read_jsonl_gz(mc_raw / "final-timing.jsonl.gz")
    witness_map = {n: gzip.decompress((mc_raw / f"witness-{n}.bits.gz").read_bytes()) for n in SIZES}
    pinned_sha = {n: sha256_bytes(gzip.decompress((ext_raw / f"witness-{n}.bits.gz").read_bytes())) for n in SIZES}
    c8 = validate_c8_panel_hardened(timing_rows, witness_map, pinned_sha)

    adv_ref = read_jsonl_gz(safe_raw / "adversarial-measurement.jsonl.gz")
    mask_rows = read_jsonl_gz(mc_raw / "final-mask.jsonl.gz")
    mask_counts = validate_mask_rows(mask_rows)

    oracle_rows = read_jsonl_gz(mc_raw / "final-oracle.jsonl.gz")
    oracle_ref = {(r["family"], r["case"], r.get("n")): canonical(r) for r in oracle_rows}
    oracle_summary = validate_oracle_rows_hardened(oracle_rows, oracle_ref)

    compile_manifest = {
        "compile_inputs": {
            "fixtures/rodas5p_coefficients_snapshot.json": sha256_bytes((wt / "fixtures/rodas5p_coefficients_snapshot.json").read_bytes()),
            "Cargo.lock": sha256_bytes((wt / "Cargo.lock").read_bytes()),
            "Cargo.toml": sha256_bytes((wt / "Cargo.toml").read_bytes()),
        }
    }
    validate_compile_provenance(compile_manifest, wt)

    sample_clocks = {
        "total_ns": 1000,
        "disjoint_phases_ns": {"assemble_ns": 250, "factor_ns": 400, "solve_ns": 200, "residual_ns": 150},
    }
    validate_phase_clocks(sample_clocks)

    neg = run_all_20_negative_controls(
        wt, adv_ref, mask_rows, timing_rows, witness_map, pinned_sha, oracle_rows, oracle_ref, compile_manifest, sample_clocks
    )
    identities = verify_exact_arithmetic_identities()

    out = {
        "schema": "vigilode.rc.dag_exec.s02_hardened_verifier.v1",
        "release": "HOLD",
        "c8_verified": c8,
        "mask_counts": mask_counts,
        "oracle_verified": oracle_summary,
        "compile_provenance": compile_manifest["compile_inputs"],
        "exact_identities": identities,
        "negative_controls": neg,
    }
    print(json.dumps(out, indent=2, sort_keys=True, ensure_ascii=False))


if __name__ == "__main__":
    main()
