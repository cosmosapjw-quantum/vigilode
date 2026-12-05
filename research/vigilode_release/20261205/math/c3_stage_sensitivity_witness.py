"""Finite exact sensitivity witness. No project imports or native solver calls."""
from fractions import Fraction as F
from pathlib import Path
import hashlib
import json
import sys

EXPECTED_FIXTURE_HASH = "211255f6125b648c6955833c3da537d9c031ec78168b2918563c29fa88c8bce6"
base = Path(__file__).resolve().parent
fixture = base / "rodas5p_coefficients_snapshot.json"
fixture_hash = hashlib.sha256(fixture.read_bytes()).hexdigest()
assert fixture_hash == EXPECTED_FIXTURE_HASH, (fixture_hash, EXPECTED_FIXTURE_HASH)
source = json.loads(fixture.read_text())

def exact64(decimal_string):
    return F.from_float(float(decimal_string))

gamma = exact64(source["gamma"])
A = [[exact64(x) for x in row] for row in source["A"]]
C = [[exact64(x) for x in row] for row in source["C"]]
c = [exact64(x) for x in source["c"]]
b = [exact64(x) for x in source["b_code"]]
H = [[exact64(x) for x in row] for row in source["H"]]
n = 8
assert len(A) == len(C) == len(c) == len(b) == n
assert len(H) == 3 and all(len(row) == n for row in H)
assert all(len(row) == n for row in A + C)
assert all(A[i][j] == C[i][j] == 0 for i in range(n) for j in range(i, n))
assert c[0] == 0 and gamma > 0
h, K, epsilon = F(1, 10), F(10000), F(1, 10**12)
s = h * gamma
residual = [epsilon] + [F(0)] * (n - 1)
m = [K * abs(ci) * h for ci in c]

# Exact perturbation operator from the native raw-U stage equation.
# Jbar_i=-K*c_i*h, J0=0, R=I. Source-time terms are unchanged and cancel.
D = [[F(0) for _ in range(n)] for _ in range(n)]
T_old = [[F(0) for _ in range(n)] for _ in range(n)]
T_new = [[F(0) for _ in range(n)] for _ in range(n)]
for i in range(n):
    for j in range(i):
        D[i][j] = -h * h * gamma * K * c[i] * A[i][j] + gamma * C[i][j]
        T_old[i][j] = abs(A[i][j]) + abs(gamma * C[i][j])
        T_new[i][j] = abs(A[i][j]) * (1 + s * m[i]) + abs(gamma * C[i][j])
        assert abs(D[i][j]) <= T_new[i][j]

def forward(operator, forcing):
    result = []
    for i in range(n):
        result.append(forcing[i] + sum(operator[i][j] * result[j] for j in range(i)))
    return result

delta = forward(D, residual)
upper_old = forward(T_old, residual)
upper_new = forward(T_new, residual)
assert all(abs(delta[i]) <= upper_new[i] for i in range(n))
assert abs(delta[1]) > upper_old[1]
assert delta[1] == D[1][0] * epsilon

# Orthogonal identity check: reconstruct signed input residuals from all stages.
reconstructed = [delta[i] - sum(D[i][j] * delta[j] for j in range(i)) for i in range(n)]
assert reconstructed == residual

# Scalar majorant readouts bound endpoint + continuous quartic data, and embedded U7.
ell_main = [abs(b[i]) + F(1, 4) * sum(abs(H[k][i]) for k in range(3)) for i in range(n)]
ell_err = [F(0)] * (n - 1) + [F(1)]

def transpose_weights(operator, ell):
    q = [F(0)] * n
    for j in reversed(range(n)):
        q[j] = ell[j] + sum(q[i] * operator[i][j] for i in range(j + 1, n))
    return q

def readout_bounds(operator, upper):
    qm = transpose_weights(operator, ell_main)
    qe = transpose_weights(operator, ell_err)
    # Forward and transpose evaluation must agree exactly, not just numerically.
    assert sum(ell_main[i] * upper[i] for i in range(n)) == sum(qm[i] * residual[i] for i in range(n))
    assert sum(ell_err[i] * upper[i] for i in range(n)) == sum(qe[i] * residual[i] for i in range(n))
    omega = [max(qm[i], qe[i]) for i in range(n)]
    return sum(omega[i] * residual[i] for i in range(n))

old_dual = readout_bounds(T_old, upper_old)
new_dual = readout_bounds(T_new, upper_new)
endpoint_delta = abs(sum(b[i] * delta[i] for i in range(n)))
embedded_delta = abs(delta[-1])
weighted_dense_proxy = sum(ell_main[i] * abs(delta[i]) for i in range(n))
assert endpoint_delta <= new_dual and embedded_delta <= new_dual
assert weighted_dense_proxy <= new_dual

def scalar_record(x):
    return {"exact_rational": str(x), "approximate_decimal": float(x)}

def coefficient_record(value):
    if isinstance(value, list):
        return [coefficient_record(x) for x in value]
    return {"source_decimal": value, "binary64_hex": float(value).hex(), "exact_rational": str(exact64(value))}

result = {
    "claim_id": "VIGILODE-RELEASE-R6-C3-STAGE-SENSITIVITY-20261205",
    "finite_assertion_status": "verified-by-exact-rational-arithmetic",
    "source_head": "f02d91fdcac409914fcef4bf66651e83559d8b45",
    "fixture_sha256": fixture_hash,
    "python_version": sys.version,
    "domain": {"problem": "f(t,y)=-K*t*y", "t0": "0", "h": str(h), "K": str(K), "epsilon": str(epsilon), "stage_count": n, "case_count": 1},
    "all_coefficient_inputs": {key: coefficient_record(source[key]) for key in ["gamma", "A", "C", "c", "b_code", "H"]},
    "stage_one": {
        "exact_sensitivity": scalar_record(D[1][0]),
        "frozen_beta": scalar_record(T_old[1][0]),
        "corrected_coupling_majorant": scalar_record(T_new[1][0]),
        "frozen_beta_failure_ratio": scalar_record(abs(D[1][0]) / T_old[1][0]),
        "old_majorant_fails": abs(delta[1]) > upper_old[1],
        "corrected_majorant_encloses": abs(delta[1]) <= upper_new[1],
    },
    "all_stages": [{"stage": i, "perturbation": scalar_record(delta[i]), "old_majorant": scalar_record(upper_old[i]), "corrected_majorant": scalar_record(upper_new[i]), "corrected_encloses": abs(delta[i]) <= upper_new[i]} for i in range(n)],
    "readouts": {
        "endpoint_perturbation": scalar_record(endpoint_delta),
        "embedded_U7_perturbation": scalar_record(embedded_delta),
        "weighted_quartic_proxy_perturbation": scalar_record(weighted_dense_proxy),
        "old_B_dual": scalar_record(old_dual),
        "corrected_B_dual": scalar_record(new_dual),
        "old_B_dual_endpoint_encloses": endpoint_delta <= old_dual,
        "old_B_dual_embedded_encloses": embedded_delta <= old_dual,
        "corrected_B_dual_all_readouts_enclose": True,
    },
    "orthogonal_checks": {"signed_residual_reconstruction_exact": True, "forward_transpose_bounds_agree_exactly": True, "per_coupling_corrected_bound_holds_exactly": True},
    "interpretation": "Finite counterexample to sufficiency of frozen beta for the declared nonautonomous stage sensitivity; finite verification of the corrected majorant for the same case.",
    "non_claims": ["No actual native adaptive solver failure established", "No benchmark or GMRES execution", "No exact-ODE dense envelope", "No claims about native floating-point roundoff"],
}
out = base / "computations/c3-stage-sensitivity-001/evidence.json"
out.write_text(json.dumps(result, indent=2) + "\n")
print(json.dumps({"result": str(out), "stage_one": result["stage_one"], "readout_approx": {k: float(v) for k,v in [("endpoint_delta",endpoint_delta),("embedded_delta",embedded_delta),("old_B_dual",old_dual),("corrected_B_dual",new_dual)]}, "corrected_all_stages_enclosed": True}, indent=2))
