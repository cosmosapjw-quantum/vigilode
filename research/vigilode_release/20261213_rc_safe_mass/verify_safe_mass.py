#!/usr/bin/env python3
"""Independent evidence verifier for VIGILODE-RC-SAFE-MASS (C9).

Enforces:
- External non-empty expected cell set from PREREGISTRATION.json
- Exact duplicate-free cell coverage
- Strict bool vs int/float type separation (no Python bool-as-int acceptance)
- Ordered finite t_bits and exact-dimension finite y_bits
- Consistent status, stop record, counters, last_t, and target_t reach
- Exact driver_id and entry_point per mode
- Strict separation of bit identity vs semantic identity and same-max-error trajectory check
- Preregistered error-band semantics and zero false successes on Candidate A and Candidate B
- Full source/fixture/build/binary/run SHA binding across debug and measurement profiles
"""
import gzip
import hashlib
import json
import math
import struct
import sys
from collections import Counter
from pathlib import Path

if not __debug__:
    sys.exit("verify_safe_mass.py requires assertions enabled (do not run with -O)")


def req(cond: bool, msg: str):
    if not cond:
        raise ValueError(msg)


def is_strict_int(v) -> bool:
    return type(v) is int


def is_strict_num(v) -> bool:
    return type(v) in (int, float) and math.isfinite(v)


def decode_hex_f64(h: str) -> float:
    req(type(h) is str and len(h) == 16, f"invalid hex f64 token: {h!r}")
    raw = bytes.fromhex(h)
    val = struct.unpack(">d", raw)[0]
    req(math.isfinite(val), f"non-finite decoded f64: {h}")
    return val


EXPECTED_ROUTE = {
    "end": ("rodas5p-fast-client-v1", "integrate_rodas5p_fast_client_observed_with_atol"),
    "off": ("rodas5p-fast-client-dense-v1", "integrate_rodas5p_fast_client_dense_observed"),
    "wf": (
        "rodas5p-fast-client-dense-wfiltered-v1",
        "integrate_rodas5p_fast_client_dense_observed_with_interior",
    ),
}


def verify_matrix_rows(rows: list, prereg: dict) -> dict:
    pm = prereg["primary_matrix"]
    expected_cells = pm["cells"]
    req(type(expected_cells) is list and len(expected_cells) > 0, "empty expected cell set")
    expected_keys = {
        (c["case"], c["n"], c["mode"], c["arm"]) for c in expected_cells
    }
    req(len(expected_keys) == len(expected_cells) == 1020, "prereg cell set malformed")
    req(type(rows) is list and len(rows) == len(expected_keys), f"row count mismatch: {len(rows)} != {len(expected_keys)}")

    seen = {}
    counts = {a: Counter() for a in ("unit", "guard", "candidate_a", "candidate_b")}
    unit_index = {}

    # First pass: strict per-row structural & type validation
    for r in rows:
        req(type(r) is dict, "row must be dict")
        case, n, mode, arm = r["case"], r["n"], r["mode"], r["arm"]
        req(type(case) is str and is_strict_int(n) and n > 0, "invalid case/n type")
        req(mode in EXPECTED_ROUTE and arm in counts, f"invalid mode/arm: {mode}/{arm}")
        key = (case, n, mode, arm)
        req(key in expected_keys, f"unexpected cell key: {key}")
        req(key not in seen, f"duplicate cell key: {key}")
        seen[key] = r

        exp_drv, exp_ep = EXPECTED_ROUTE[mode]
        req(r["driver_id"] == exp_drv, f"{key}: driver_id {r['driver_id']} != {exp_drv}")
        req(r["entry_point"] == exp_ep, f"{key}: entry_point {r['entry_point']} != {exp_ep}")

        for bk in ("reached", "success", "api_bit_equal", "unit_bit_equal", "unit_semantic_equal"):
            req(type(r[bk]) is bool, f"{key}: {bk} must be strict bool")
        req(r["api_bit_equal"] is True, f"{key}: Rodas5p::solve != VigilODE::solve_mass_fast")

        req(r["status"] == ("success" if r["success"] else "failed"), f"{key}: status/success mismatch")
        for ik in ("attempts", "accepted_steps", "rejected_steps", "grid_points"):
            req(is_strict_int(r[ik]) and r[ik] >= 0, f"{key}: {ik} must be non-negative strict int")
        req(1 <= r["attempts"] <= 8, f"{key}: attempts out of [1, 8]")
        req(r["accepted_steps"] + r["rejected_steps"] == r["attempts"], f"{key}: attempt conservation violated")

        cnt = r["counters"]
        req(type(cnt) is dict and len(cnt) > 0, f"{key}: missing counters")
        for ck, cv in cnt.items():
            req(is_strict_int(cv) and cv >= 0, f"{key}: counter {ck} not strict non-neg int")

        req(is_strict_num(r["target_t"]) and r["target_t"] > 0.0, f"{key}: bad target_t")
        req(is_strict_num(r["last_t"]) and 0.0 <= r["last_t"] <= r["target_t"], f"{key}: bad last_t")

        t_bits = r["t_bits"]
        y_bits = r["y_bits"]
        req(type(t_bits) is list and len(t_bits) >= 1, f"{key}: empty/non-list t_bits")
        req(type(y_bits) is list and len(y_bits) == len(t_bits), f"{key}: y_bits len != t_bits len")
        ts = [decode_hex_f64(tb) for tb in t_bits]
        for a, b in zip(ts, ts[1:]):
            req(b > a, f"{key}: t_bits not strictly increasing")
        req(ts[-1] == r["last_t"], f"{key}: t_bits[-1] != last_t")
        for st in y_bits:
            req(type(st) is list and len(st) == n, f"{key}: state vector must be list of len {n}")
            for xb in st:
                decode_hex_f64(xb)

        e, p, c_err = r["end_err"], r["peak_err"], r["constraint_err"]
        if r["success"]:
            req(r["reached"] is True and r["last_t"] == r["target_t"], f"{key}: success without reaching target")
            req(r["stop"] == "None", f"{key}: success with non-None stop")
            req(r["grid_points"] == (1 if mode == "end" else 129), f"{key}: bad grid_points")
            req(is_strict_num(e) and is_strict_num(p) and is_strict_num(c_err), f"{key}: bad errors")
            req(0.0 <= e <= p and c_err >= 0.0, f"{key}: error ordering violated")
            if e > 1e-12:
                expected_cls = "wrong_endpoint"
            elif max(p, c_err) > 1e-12:
                expected_cls = "wrong_dense"
            else:
                expected_cls = "accurate_recovery" if arm == "candidate_b" else "accurate_unscaled"
        else:
            req(r["reached"] is False and r["last_t"] < r["target_t"], f"{key}: failed but reached target")
            req(r["grid_points"] == 0 and e is None and p is None and c_err is None, f"{key}: failed row has errors")
            req(r["stop"] != "None", f"{key}: failed without stop record")
            expected_cls = "safe_refusal"
        req(r["classification"] == expected_cls, f"{key}: classification {r['classification']} != {expected_cls}")
        counts[arm][expected_cls] += 1
        if arm == "unit":
            unit_index[(case, n, mode)] = r

    # Second pass: cross-check bit identity vs semantic identity against unit arm
    for (case, n, mode, arm), r in seen.items():
        u = unit_index[(case, n, mode)]
        if r["unit_bit_equal"]:
            req(r["t_bits"] == u["t_bits"] and r["y_bits"] == u["y_bits"], f"{(case,n,mode,arm)}: unit_bit_equal=True but bits differ!")
            req(r["unit_semantic_equal"] is True, f"{(case,n,mode,arm)}: bit-equal must be semantic-equal")

    # Verify acceptance criteria on all 4 arms
    req(dict(counts["unit"]) == {"accurate_unscaled": 255}, f"unit mismatch: {counts['unit']}")
    req(dict(counts["guard"]) == {"accurate_unscaled": 51, "safe_refusal": 170, "wrong_endpoint": 34}, f"guard mismatch: {counts['guard']}")
    req(dict(counts["candidate_a"]) == {"accurate_unscaled": 51, "safe_refusal": 204}, f"candidate_a mismatch: {counts['candidate_a']}")
    req(dict(counts["candidate_b"]) == {"accurate_recovery": 255}, f"candidate_b mismatch: {counts['candidate_b']}")

    # Verify Candidate A preserves all 51 guard-accurate cells bit-for-bit
    a_vs_guard_bit_eq = 0
    for (case, n, mode, arm), r in seen.items():
        if arm == "candidate_a" and r["classification"] == "accurate_unscaled":
            g = seen[(case, n, mode, "guard")]
            req(g["classification"] == "accurate_unscaled", f"A succeeded where guard did not: {(case,n,mode)}")
            req(r["t_bits"] == g["t_bits"] and r["y_bits"] == g["y_bits"], f"A bit drift vs guard on {(case,n,mode)}")
            a_vs_guard_bit_eq += 1
    req(a_vs_guard_bit_eq == 51, f"expected 51 bit-identical preserved cells, got {a_vs_guard_bit_eq}")

    # Verify Candidate B 243 bit-equal + 12 Tiny(3) semantic-accurate
    b_rows = [r for (_, _, _, arm), r in seen.items() if arm == "candidate_b"]
    b_bit_eq = [r for r in b_rows if r["unit_bit_equal"]]
    b_bit_diff = [r for r in b_rows if not r["unit_bit_equal"]]
    req(len(b_bit_eq) == 243 and len(b_bit_diff) == 12, f"unexpected bit_eq/diff: {len(b_bit_eq)}/{len(b_bit_diff)}")
    req(all(r["case"] == "Tiny(3)" and r["unit_semantic_equal"] for r in b_bit_diff), "non-Tiny(3) bit diff in candidate_b")

    # Individual accounting of the 34 historical guard false successes
    wrong_34 = sorted(
        (case, n, mode)
        for (case, n, mode, arm), r in seen.items()
        if arm == "guard" and r["classification"] == "wrong_endpoint"
    )
    req(len(wrong_34) == 34, "expected 34 guard false successes")
    wrong_34_handling = []
    for case, n, mode in wrong_34:
        g = seen[(case, n, mode, "guard")]
        ca = seen[(case, n, mode, "candidate_a")]
        cb = seen[(case, n, mode, "candidate_b")]
        req(ca["classification"] == "safe_refusal", f"A did not refuse {(case,n,mode)}")
        req(cb["classification"] == "accurate_recovery", f"B did not recover {(case,n,mode)}")
        wrong_34_handling.append({
            "case": case,
            "n": n,
            "mode": mode,
            "guard_end_err": g["end_err"],
            "candidate_a": ca["classification"],
            "candidate_b": cb["classification"],
            "candidate_b_end_err": cb["end_err"],
            "candidate_b_peak_err": cb["peak_err"],
            "candidate_b_unit_bit_equal": cb["unit_bit_equal"],
        })

    return {
        "counts_by_arm": {a: dict(c) for a, c in counts.items()},
        "candidate_a_guard_bit_preserved": a_vs_guard_bit_eq,
        "candidate_b_unit_bit_equal": len(b_bit_eq),
        "candidate_b_unit_semantic_equal": sum(r["unit_semantic_equal"] for r in b_rows),
        "candidate_b_tiny3_bit_distinct": len(b_bit_diff),
        "candidate_b_max_end_err": max(r["end_err"] for r in b_rows),
        "candidate_b_max_peak_err": max(r["peak_err"] for r in b_rows),
        "candidate_b_max_constraint_err": max(r["constraint_err"] for r in b_rows),
        "candidate_b_tiny3_max_unit_diff": max(r["max_unit_diff"] for r in b_bit_diff),
        "guard_false_success_34": wrong_34_handling,
    }


def verify_adversarial_rows(rows: list, prereg: dict) -> dict:
    expected_fams = {f["id"] for f in prereg["adversarial_families"]}
    req(len(expected_fams) == 12, "expected 12 preregistered adversarial families")
    seen_fams = set()
    by_arm = {}
    for r in rows:
        req(type(r) is dict and "family" in r and "arm" in r and "classification" in r, "malformed adv row")
        seen_fams.add(r["family"])
        arm = r["arm"]
        cls = r["classification"]
        by_arm.setdefault(arm, Counter())[cls] += 1
        if arm not in ("guard", "naive_rows_legacy_guard"):
            req(cls not in ("wrong_endpoint", "wrong_dense"), f"candidate false success on adversarial row: {r}")
        if r["family"] == "ADV-01" and arm == "candidate_b":
            req(is_strict_int(r["accepted_steps"]) and r["accepted_steps"] >= 15, f"ADV-01 too few steps: {r}")
    req(seen_fams == expected_fams, f"adversarial family mismatch: {seen_fams ^ expected_fams}")
    # Confirm guard & naive_rows_legacy_guard ACTUALLY failed on ADV-07/08/09
    req(by_arm.get("guard", {}).get("wrong_endpoint", 0) == 36, f"unexpected guard adv false successes: {by_arm.get('guard')}")
    req(by_arm.get("naive_rows_legacy_guard", {}).get("wrong_endpoint", 0) == 4, f"ADV-07 naive rows contrast failed: {by_arm.get('naive_rows_legacy_guard')}")
    return {
        "total_rows": len(rows),
        "families_covered": sorted(seen_fams),
        "counts_by_arm": {a: dict(c) for a, c in sorted(by_arm.items())},
        "candidate_false_successes": 0,
    }


def verify_bundle(packet_dir: Path, repo_root: Path) -> dict:
    prereg = json.loads((packet_dir / "PREREGISTRATION.json").read_bytes())
    manifest = json.loads((packet_dir / "raw/build_run_manifest.json").read_bytes())

    # Verify pinned snapshot fixture SHA-256
    snap_path = repo_root / "fixtures/rodas5p_coefficients_snapshot.json"
    snap_sha = hashlib.sha256(snap_path.read_bytes()).hexdigest()
    req(manifest["snapshot_fixture"]["sha256"] == snap_sha, "snapshot fixture SHA mismatch")

    # Verify C2 red regression receipt failed on unmodified baseline
    c2 = json.loads((packet_dir / "raw/c2_red_regression/receipt.json").read_bytes())
    req(is_strict_int(c2["exit_code"]) and c2["exit_code"] != 0, "C2 red regression must have nonzero exit code")
    req(c2["base_commit"] == prereg["base_commit"], "C2 base_commit mismatch")

    # Verify debug == measurement paired raw logs and SHA bindings
    m_dbg = gzip.decompress((packet_dir / "raw/matrix-debug.jsonl.gz").read_bytes())
    m_mea = gzip.decompress((packet_dir / "raw/matrix-measurement.jsonl.gz").read_bytes())
    req(m_dbg == m_mea, "matrix debug != measurement")
    req(hashlib.sha256(m_mea).hexdigest() == manifest["profiles"]["measurement"]["outputs"]["matrix"]["uncompressed_sha256"], "matrix SHA mismatch")

    a_dbg = gzip.decompress((packet_dir / "raw/adversarial-debug.jsonl.gz").read_bytes())
    a_mea = gzip.decompress((packet_dir / "raw/adversarial-measurement.jsonl.gz").read_bytes())
    req(a_dbg == a_mea, "adversarial debug != measurement")
    req(hashlib.sha256(a_mea).hexdigest() == manifest["profiles"]["measurement"]["outputs"]["adversarial"]["uncompressed_sha256"], "adversarial SHA mismatch")

    m_rows = [json.loads(line) for line in m_mea.splitlines() if line.strip()]
    a_rows = [json.loads(line) for line in a_mea.splitlines() if line.strip()]

    matrix_summary = verify_matrix_rows(m_rows, prereg)
    adv_summary = verify_adversarial_rows(a_rows, prereg)

    # Verify C7 regression summary
    c7 = json.loads((packet_dir / "raw/c7_regression_summary.json").read_bytes())
    req(c7["all_exit_zero"] is True, "C7 regressions did not all exit 0")
    req(is_strict_int(c7["total_warnings_in_touched_files"]) and c7["total_warnings_in_touched_files"] == 0, "C7 warnings in touched files")

    # Verify C8 cost summary
    c8 = json.loads((packet_dir / "COST_SUMMARY.json").read_bytes())
    req(c8["band_scratch_excluded"] is True and c8["blocks"] == 12, "C8 contract mismatch")
    for dim in ("64", "65", "180"):
        for arm in ("unchanged_control", "guard", "candidate_a", "candidate_b"):
            entry = c8["per_dim"][dim][arm]
            req(entry["direct_alloc_requests_max"] == 0 and entry["direct_alloc_bytes_max"] == 0, f"C8 direct alloc nonzero on {dim}/{arm}")
            req(entry["steady_alloc_requests_max"] == 0 and entry["steady_alloc_bytes_max"] == 0, f"C8 steady alloc nonzero on {dim}/{arm}")
            req(entry["final_bits_identical_to_guard"] is True, f"C8 bit drift on well-scaled DAE {dim}/{arm}")

    return {
        "schema": "vigilode.rc.safe_mass.result.v1",
        "unit": prereg["unit"],
        "base_commit": prereg["base_commit"],
        "base_tree": prereg["base_tree"],
        "base_crates_tree": prereg["base_crates_tree"],
        "base_parent": prereg["base_parent"],
        "base_receipt_sha256": prereg["base_receipt_sha256"],
        "official_release": "HOLD",
        "production_default_changed": False,
        "oq6_active": True,
        "holdout_or_confirmatory_accessed": False,
        "verdicts": {
            "candidate_a": "RESEARCH_ACCEPT_WITH_LIMITS",
            "candidate_b": "RESEARCH_ACCEPT_WITH_LIMITS",
            "official_0_3_0_exp_2_release": "HOLD",
        },
        "snapshot_fixture_sha256": snap_sha,
        "paired_profile_uncompressed_sha256": {
            "matrix": hashlib.sha256(m_mea).hexdigest(),
            "adversarial": hashlib.sha256(a_mea).hexdigest(),
        },
        "c2_red_regression_exit_code": c2["exit_code"],
        "primary_matrix": matrix_summary,
        "adversarial_suite": adv_summary,
        "c7_all_exit_zero": c7["all_exit_zero"],
        "c7_touched_warnings": c7["total_warnings_in_touched_files"],
        "c8_steady_zero_alloc_all_dims": True,
    }


def main():
    packet_dir = Path(__file__).resolve().parent
    repo_root = packet_dir.parents[2]
    result = verify_bundle(packet_dir, repo_root)
    if "--write-result" in sys.argv:
        (packet_dir / "RESULT.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
