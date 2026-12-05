"""Finite exact discriminators for the completed dense-row cache proposal.

Run only through the adjacent frozen Mathbox contract. No external dependencies.
"""
from fractions import Fraction as F
from pathlib import Path
import json
import struct


def frac_bits(bits):
    return F(struct.unpack(">d", bytes.fromhex(bits))[0])


def show(value):
    return f"{value.numerator}/{value.denominator}"


def rows(matrix, stages):
    return [sum((a * u for a, u in zip(row, stages)), F(0)) for row in matrix]


def grouped(theta, y0, y1, d):
    return (1 - theta) * y0 + theta * (y1 + (1 - theta) * (d[0] + theta * (d[1] + theta * d[2])))


def power_coefficients(y0, y1, d):
    return [y0, y1 - y0 + d[0], d[1] - d[0], d[2] - d[1], -d[2]]


def eval_power(coeff, theta):
    value = F(0)
    for c in reversed(coeff):
        value = value * theta + c
    return value


def derivative_grouped(theta, y0, y1, d, h):
    a = d[0] + theta * (d[1] + theta * d[2])
    a_prime = d[1] + 2 * theta * d[2]
    return (y1 - y0 + (1 - 2 * theta) * a + theta * (1 - theta) * a_prime) / h


def main():
    root = Path(__file__).resolve().parent
    coefficient_data = json.loads((root / "inputs/rodas5p_coefficients_snapshot.json").read_text())
    H = [[F(float(x)) for x in row] for row in coefficient_data["H"]]
    y0, y1, h = F(1, 4), F(1, 8), F(1, 32)
    theta_values = list(map(F, [0, F(1, 4), F(1, 2), F(3, 4), 1]))
    stages = [
        [F(0)] * 8,
        [F((-1) ** j * (j + 1), 2 ** (j + 2)) for j in range(8)],
        [F(0)] * 7 + [F(1, 1024)],
    ]
    checks = []
    for stage_id, stage in enumerate(stages):
        cached = rows(H, stage)
        coeff = power_coefficients(y0, y1, cached)
        deriv = [F(i) * coeff[i] / h for i in range(1, len(coeff))]
        for theta in theta_values:
            direct = sum((theta * (1-theta) * theta**r * H[r][j] * stage[j]
                          for r in range(3) for j in range(8)), (1-theta)*y0+theta*y1)
            value = grouped(theta, y0, y1, cached)
            dvalue = derivative_grouped(theta, y0, y1, cached, h)
            checks.append({"stage_id": stage_id, "theta": show(theta),
                           "value_equals_direct_observation": value == direct,
                           "value_equals_power_form": value == eval_power(coeff, theta),
                           "physical_derivative_equals_power_form": dvalue == eval_power(deriv, theta)})

    # An endpoint-only test misses this actual-coefficient stale cache error.
    old_stage = stages[0]
    new_stage = stages[2]
    old_rows, new_rows = rows(H, old_stage), rows(H, new_stage)
    stale_difference = grouped(F(1, 2), y0, y1, new_rows) - grouped(F(1, 2), y0, y1, old_rows)
    stale = {
        "changed_stage": 7, "stage_increment": "1/1024", "theta": "1/2",
        "changed_rows": [show(x-y) for x,y in zip(new_rows,old_rows)],
        "interior_difference": show(stale_difference), "interior_difference_float": float(stale_difference),
        "endpoints_unchanged": all(grouped(t,y0,y1,new_rows)==grouped(t,y0,y1,old_rows) for t in [F(0),F(1)]),
        "nonzero_interior_difference": stale_difference != 0,
        "classification": "Exact finite counterexample to validating stage-generation freshness from endpoints alone."
    }

    native = json.loads((root / "inputs/native_export.json").read_text())
    denominators = []
    for case in native["cases"]:
        bits = case["packet_bits"]
        d0,d1,d2 = map(frac_bits,bits["d_inf"])
        captured = frac_bits(bits["s4_half"])
        recomputed_exact = F(1,4)*(d0+F(1,2)*(d1+F(1,2)*d2))+F(7,384)
        q_mid = -recomputed_exact/captured
        denominators.append({
            "case":case["case"],"captured_s4_half":show(captured),
            "exact_recomputed_s4_half":show(recomputed_exact),
            "difference":show(captured-recomputed_exact),
            "difference_float":float(captured-recomputed_exact),
            "represented_q_at_half":show(q_mid),"q_at_half_plus_one":show(q_mid+1),
            "distinct_representations":captured != recomputed_exact,
            "classification":"Finite representation discriminator; preserve captured denominator and do not infer exact midpoint normalization from separately rounded constants."
        })

    work=[]
    for m in [0,1,4,16]:
        work.append({"interior_queries":m,
          "C2_lifted_old_row_sets":1+2*m if m else 0,
          "C2_lifted_new_row_sets":1 if m else 0,
          "C2_unlifted_old_row_sets":2*m,
          "C2_unlifted_new_row_sets":1 if m else 0,
          "C3_old_row_sets_per_completed_attempt":1+2*m,
          "C3_new_row_sets_per_completed_attempt":1,
          "products_per_row_set_per_component":24,
          "accumulations_per_row_set_per_component":24})
    passed = all(all(c[k] for k in c if k not in {"stage_id","theta"}) for c in checks)
    passed = passed and stale["endpoints_unchanged"] and stale["nonzero_interior_difference"]
    passed = passed and all(d["distinct_representations"] for d in denominators)
    result={"schema":"frg-vigilode-cache-constructive-check-1","all_declared_checks_passed":passed,
      "exact_observation_comparisons":checks,"stale_generation_counterexample":stale,
      "captured_denominator_discriminators":denominators,"source_level_work_counts":work,
      "production_implementation_status":"NOT_IMPLEMENTED_BY_THIS_AGENT",
      "claims_excluded":["native Rust parity","performance qualification","live stage quotient","universal nonlinear certificate"]}
    target=root/"computations/cache-001/evidence.json"
    target.parent.mkdir(parents=True,exist_ok=True)
    target.write_text(json.dumps(result,indent=2)+"\n")
    print(json.dumps({"all_declared_checks_passed":passed,"exact_observation_points":len(checks),
      "stale_generation_interior_difference":show(stale_difference),
      "denominator_discriminator_cases":len(denominators)}))
    raise SystemExit(0 if passed else 1)


if __name__=="__main__":
    main()
