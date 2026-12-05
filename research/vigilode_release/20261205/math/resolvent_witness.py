from fractions import Fraction as F
from pathlib import Path
import hashlib
import json

def add(a, b):
    return [[a[i][j] + b[i][j] for j in range(2)] for i in range(2)]

def scale(x, a):
    return [[x * a[i][j] for j in range(2)] for i in range(2)]

def sub(a, b):
    return add(a, scale(-1, b))

def mul(a, b):
    return [[sum(a[i][k] * b[k][j] for k in range(2)) for j in range(2)] for i in range(2)]

def transpose(a):
    return [[a[j][i] for j in range(2)] for i in range(2)]

def det(a):
    return a[0][0] * a[1][1] - a[0][1] * a[1][0]

def inverse(a):
    return scale(1 / det(a), [[a[1][1], -a[0][1]], [-a[1][0], a[0][0]]])

I = [[F(1), F(0)], [F(0), F(1)]]
N = [[F(0), F(1)], [F(0), F(-1)]]
s = F(1, 10)
rows = []
for M in [100, 10000, 1000000]:
    L = [[F(-M), F(0)], [F(0), F(0)]]
    J = add(L, N)
    R_L = inverse(sub(I, scale(s, L)))
    R_J = inverse(sub(I, scale(s, J)))
    D = sub(R_J, R_L)
    assert mul(sub(I, scale(s, L)), R_L) == I
    assert mul(sub(I, scale(s, J)), R_J) == I
    assert D == scale(s, mul(mul(R_J, N), R_L))
    commutator = sub(mul(L, N), mul(N, L))
    assert commutator != scale(0, I)
    symJ = scale(F(1, 2), add(J, transpose(J)))
    assert symJ[0][0] < 0 and det(symJ) > 0
    assert D[1][1] == F(-1, 11)
    rows.append({
        'M': M,
        'resolvent_difference_exact': [[str(x) for x in r] for r in D],
        'resolvent_identity_exact': True,
        'noncommuting': True,
        'symmetric_J_negative_definite': True,
        'symmetric_J_determinant_exact': str(det(symJ)),
        'norm_lower_bound_exact': str(abs(D[1][1])),
        'lower_bound_times_sM_squared_exact': str(abs(D[1][1]) * (s * M) ** 2),
    })
result = {
    'repository_head': 'f02d91fdcac409914fcef4bf66651e83559d8b45',
    'scope': 'finite exact rational resolvent witness, no native solver execution',
    'status': 'exact-arithmetic-verified',
    's': str(s),
    'N': [[str(x) for x in r] for r in N],
    'N_spectral_norm': 'sqrt(2), independent of M',
    'rows': rows,
    'implication': 'full-space O(s||N||/(sM)^2) inference is false without coercivity or invariant-fast-subspace assumptions',
    'not_established': 'complete dense algorithm order counterexample, native implementation behavior, runtime performance',
    'script_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
    'contract_sha256': hashlib.sha256(Path(__file__).with_name('CONTRACT.md').read_bytes()).hexdigest(),
}
target = Path(__file__).with_name('resolvent_witness.json')
target.write_text(json.dumps(result, indent=2) + '\n')
print(json.dumps(result, indent=2))
