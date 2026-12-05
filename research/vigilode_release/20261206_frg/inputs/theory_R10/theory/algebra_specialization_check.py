#!/usr/bin/env python3
"""One exact witness solve plus 12 monomial controls; no rank/spark rerun."""
from fractions import Fraction as F
from pathlib import Path
import hashlib
import json
from math import gcd, lcm

ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "inventory/snapshots/fixtures/rodas5p_coefficients_snapshot.json"
PRIOR = ROOT / "theory/algebra_exact_run/evidence.json"
OUTPUT = ROOT / "theory/algebra_specialization_run/evidence.json"


def solve_once(matrix, rhs):
    n = len(rhs)
    aug = [row[:] + [value] for row, value in zip(matrix, rhs)]
    for k in range(n):
        p = next(i for i in range(k, n) if aug[i][k] != 0)
        aug[k], aug[p] = aug[p], aug[k]
        pivot = aug[k][k]
        aug[k] = [x / pivot for x in aug[k]]
        for i in range(n):
            if i != k:
                fac = aug[i][k]
                aug[i] = [x - fac * y for x, y in zip(aug[i], aug[k])]
    return [row[-1] for row in aug]


def main():
    previous = json.loads(PRIOR.read_text())
    fixture = json.loads(FIXTURE.read_text())
    fixture_hash = hashlib.sha256(FIXTURE.read_bytes()).hexdigest()
    assert fixture_hash == previous["fixture_sha256"]
    assert previous["readout"]["rank"] == 5
    cv = lambda row: [F.from_float(float(x)) for x in row]
    c = [cv(fixture["b_code"]), [F(0)] * 7 + [F(1)]]
    c += [cv(row) for row in fixture["H"]]
    columns = previous["readout"]["pivot_columns"]
    target = [F(0)] * 4 + [F(1)]
    local = solve_once([[row[j] for j in columns] for row in c], target)
    witness = [F(0)] * 8
    for j, x in zip(columns, local):
        witness[j] = x
    observed = [sum((a * b for a, b in zip(row, witness)), F(0)) for row in c]
    assert observed == target
    denominator = lcm(*(x.denominator for x in witness))
    numerators = [int(x * denominator) for x in witness]
    common = gcd(denominator, gcd(*numerators))
    denominator //= common
    numerators = [x // common for x in numerators]
    assert [F(x, denominator) for x in numerators] == witness

    controls = []
    for m in (1, 2, 3):
        for ell in (1, 2, 3, 4):
            # lambda^j is a basis of Q[lambda]/(lambda^ell), 0<=j<ell.
            killed = [j for j in range(ell) if j + m >= ell]
            surviving_images = [j + m for j in range(ell) if j + m < ell]
            expected = list(range(max(ell - m, 0), ell))
            assert killed == expected
            assert len(killed) == min(m, ell)
            assert len(set(surviving_images)) == len(surviving_images)
            controls.append({"m": m, "ell": ell,
                             "annihilator_monomial_exponents": killed,
                             "tor_q_dimension": len(killed),
                             "total_specialized_kernel_q_dimension": 3 * ell + len(killed)})

    assert F(1, 2)**3 * (1 - F(1, 2)) == F(1, 16)
    assert F(3, 4)**3 * (1 - F(3, 4)) == F(27, 256)
    result = {
        "status": "finite_exact_assertions_verified",
        "review_status": "derived_plus_finite_exact_checked; independently_reviewed_NOT_RUN",
        "source_head_reused": previous["source_head_supplied_by_coordinator"],
        "fixture_sha256": fixture_hash,
        "prior_evidence_sha256": hashlib.sha256(PRIOR.read_bytes()).hexdigest(),
        "rank_reused": 5, "rank_sweeps_executed": 0, "spark_sweeps_executed": 0,
        "exact_linear_systems_solved": 1, "solve_shape": [5, 5],
        "reused_pivot_columns": columns,
        "witness_fraction_entries": [str(x) for x in witness],
        "witness_common_denominator": str(denominator),
        "witness_integer_numerators": [str(x) for x in numerators],
        "witness_display_f64": [float(x) for x in witness],
        "C_times_witness": [str(x) for x in observed],
        "C_lambda_m_times_witness": ["0", "0", "0", "0", "lambda^m"],
        "monomial_controls": controls,
        "dense_direction": "theta^3*(1-theta)",
        "dense_midpoint": "1/16", "dense_sup_0_1": "27/256",
        "non_claims": ["No independent R6 review of this supplement",
                       "No new rank/spark/native solver sweep",
                       "No optimized solver or G0 performance result"]}
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({"witness_denominator": str(denominator),
                      "witness_numerators": [str(x) for x in numerators],
                      "witness_display_f64": [float(x) for x in witness],
                      "monomial_case_count": len(controls),
                      "C_v": [str(x) for x in observed]}, indent=2))


if __name__ == "__main__":
    main()
