#!/usr/bin/env python3
"""Negative and positive evidence harness controls for VIGILODE-RC-SAFE-MASS (C9).

Retains all 5 legacy synthetic negative controls from 20261212_rc_rows/evidence_controls.py
and adds 9 new self-failing negative controls exercising verify_safe_mass.py directly
(including strict bool vs int, duplicate/missing cells, unordered t_bits, wrong state dim,
driver_id mismatch, success without target reach, same-max-error-different-trajectory
bit-identity spoofing, and snapshot fixture SHA tampering).
"""
import copy
import gzip
import json
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
REPO = ROOT.parents[2]
sys.path.insert(0, str(ROOT))
import verify_safe_mass as verifier


def f64_hex(x: float) -> str:
    return struct.pack(">d", x).hex()


def run_legacy_5_controls():
    legacy_script = REPO / "research/vigilode_release/20261212_rc_rows/evidence_controls.py"
    proc = subprocess.run([sys.executable, "-B", str(legacy_script)], capture_output=True, text=True, check=True)
    assert "5 legacy acceptances rejected" in proc.stdout, proc.stdout
    return proc.stdout.strip()


def assert_verifier_rejects(name: str, fn):
    try:
        fn()
    except ValueError as e:
        return {"control": name, "rejected": True, "reason": str(e)}
    raise AssertionError(f"Negative control {name!r} was NOT rejected by verify_safe_mass!")


def main():
    legacy_msg = run_legacy_5_controls()
    prereg = json.loads((ROOT / "PREREGISTRATION.json").read_bytes())
    raw_bytes = gzip.decompress((ROOT / "raw/matrix-measurement.jsonl.gz").read_bytes())
    base_rows = [json.loads(line) for line in raw_bytes.splitlines() if line.strip()]

    # Positive control on unmodified real data
    verifier.verify_matrix_rows(base_rows, prereg)

    controls = []

    # NC-01: bool masquerading as int (attempts = True)
    def nc_bool_as_int():
        rows = copy.deepcopy(base_rows)
        rows[0]["attempts"] = True
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_01_bool_as_int_attempts", nc_bool_as_int))

    # NC-02: duplicate cell key
    def nc_dup():
        rows = copy.deepcopy(base_rows)
        rows[-1] = copy.deepcopy(rows[0])
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_02_duplicate_cell_row", nc_dup))

    # NC-03: missing expected cell
    def nc_missing():
        rows = copy.deepcopy(base_rows[:-1])
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_03_missing_expected_cell", nc_missing))

    # NC-04: unordered t_bits
    def nc_unordered_t():
        rows = copy.deepcopy(base_rows)
        for r in rows:
            if len(r["t_bits"]) >= 2:
                r["t_bits"] = list(reversed(r["t_bits"]))
                break
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_04_unordered_t_bits", nc_unordered_t))

    # NC-05: wrong state vector dimension
    def nc_wrong_dim():
        rows = copy.deepcopy(base_rows)
        rows[0]["y_bits"][0] = rows[0]["y_bits"][0][:-1]
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_05_wrong_state_dimension", nc_wrong_dim))

    # NC-06: driver_id mismatch for mode
    def nc_driver():
        rows = copy.deepcopy(base_rows)
        for r in rows:
            if r["mode"] == "wf":
                r["driver_id"] = "rodas5p-fast-client-v1"
                break
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_06_driver_id_mismatch", nc_driver))

    # NC-07: success without reaching target time
    def nc_unreached():
        rows = copy.deepcopy(base_rows)
        for r in rows:
            if r["success"]:
                r["last_t"] = r["target_t"] * 0.5
                r["t_bits"][-1] = f64_hex(r["last_t"])
                break
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_07_success_without_target_reached", nc_unreached))

    # NC-08: Same max error (5e-13), different trajectory (+5e-13 vs -5e-13) spoofing bit equality!
    def nc_same_max_err_diff_traj():
        rows = copy.deepcopy(base_rows)
        for r in rows:
            if r["arm"] == "candidate_b" and r["unit_bit_equal"]:
                y_end_val = struct.unpack(">d", bytes.fromhex(r["y_bits"][-1][0]))[0]
                # Flip trajectory by 5e-13 while keeping end_err <= 1e-12 and claiming unit_bit_equal=True
                r["y_bits"][-1][0] = f64_hex(y_end_val + 5.0e-13)
                r["end_err"] = 5.0e-13
                r["peak_err"] = max(r["peak_err"], 5.0e-13)
                r["unit_bit_equal"] = True
                break
        verifier.verify_matrix_rows(rows, prereg)
    controls.append(assert_verifier_rejects("nc_08_same_max_error_different_trajectory", nc_same_max_err_diff_traj))

    # NC-09: Tampered snapshot fixture SHA-256 in build_run_manifest.json
    def nc_snapshot_sha():
        with tempfile.TemporaryDirectory() as td:
            td_path = Path(td)
            for name in ("PREREGISTRATION.json", "COST_SUMMARY.json"):
                (td_path / name).write_bytes((ROOT / name).read_bytes())
            raw_dir = td_path / "raw"
            raw_dir.mkdir()
            (raw_dir / "c2_red_regression").mkdir()
            (raw_dir / "c2_red_regression/receipt.json").write_bytes((ROOT / "raw/c2_red_regression/receipt.json").read_bytes())
            for fn in ("matrix-debug.jsonl.gz", "matrix-measurement.jsonl.gz", "adversarial-debug.jsonl.gz", "adversarial-measurement.jsonl.gz", "c7_regression_summary.json"):
                (raw_dir / fn).write_bytes((ROOT / "raw" / fn).read_bytes())
            man = json.loads((ROOT / "raw/build_run_manifest.json").read_bytes())
            man["snapshot_fixture"]["sha256"] = "0" * 64
            (raw_dir / "build_run_manifest.json").write_text(json.dumps(man))
            verifier.verify_bundle(td_path, REPO)
    controls.append(assert_verifier_rejects("nc_09_snapshot_fixture_sha_tamper", nc_snapshot_sha))

    # Demonstrate semantic vs bit separation explicitly on synthetic same-max-error trajectories
    y_a = 1.0 + 5.0e-13
    y_b = 1.0 - 5.0e-13
    same_max_err_demo = {
        "y_a_hex": f64_hex(y_a),
        "y_b_hex": f64_hex(y_b),
        "err_a": abs(y_a - 1.0),
        "err_b": abs(y_b - 1.0),
        "max_errors_equal": abs(abs(y_a - 1.0) - abs(y_b - 1.0)) < 1e-16,
        "bits_equal": f64_hex(y_a) == f64_hex(y_b),
    }
    assert same_max_err_demo["max_errors_equal"] and not same_max_err_demo["bits_equal"]

    report = {
        "schema": "vigilode.rc.safe_mass.evidence_controls.v1",
        "legacy_5_controls": legacy_msg,
        "new_controls_count": len(controls),
        "all_new_controls_rejected": all(c["rejected"] for c in controls),
        "controls": controls,
        "same_max_error_different_trajectory_demo": same_max_err_demo,
    }
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
