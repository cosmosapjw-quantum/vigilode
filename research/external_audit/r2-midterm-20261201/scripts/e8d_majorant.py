"""E8(d): R2-N03 comparison recurrence v_n = 0, v_i = (s_i + |D_{i,i+1}| v_{i+1})/|D_ii| against the exact weighted inverse norm of random upper-bidiagonal D (exact rationals)."""
import json, random, sys
from fractions import Fraction as F
random.seed(20261201)
def inv_norm_exact(d, u, s):
    n = len(d); Inv = [[F(0)] * n for _ in range(n)]
    for c in range(n):                                     # solve D x = e_c by back substitution
        x = [F(0)] * n
        for i in range(n - 1, -1, -1):
            r = (F(1) if i == c else F(0)) - (u[i] * x[i + 1] if i + 1 < n else F(0)); x[i] = r / d[i]
        for i in range(n): Inv[i][c] = x[i]
    return max(sum(abs(Inv[i][j]) * s[j] for j in range(n)) / s[i] for i in range(n))
def recurrence(d, u, s):
    n = len(d); v = [F(0)] * (n + 1)
    for i in range(n - 1, -1, -1): v[i] = (s[i] + (abs(u[i]) * v[i + 1] if i + 1 < n else F(0))) / abs(d[i])
    return max(v[i] / s[i] for i in range(n))
tests = fails = 0; equal = 0; worst = F(0); mx = 0
for n in range(1, 9):
    for _ in range(300):
        d = [F(random.randint(1, 50), random.randint(1, 20)) * random.choice((1, -1)) for _ in range(n)]
        u = [F(random.randint(-60, 60), random.randint(1, 10)) for _ in range(max(n - 1, 0))]
        s = [F(random.randint(1, 30), random.randint(1, 10)) for _ in range(n)]
        a, b = inv_norm_exact(d, u, s), recurrence(d, u, s)
        tests += 1
        if b < a: fails += 1
        if a == b: equal += 1
res = {"tests": tests, "recurrence_below_exact_norm (violations)": fails, "equal_to_exact_norm": equal, "claim": "recurrence is an upper bound and equals the exact weighted inverse norm for upper-bidiagonal D"}
# sharpness of the claim for a non-bidiagonal perturbation is out of scope
json.dump(res, open(sys.argv[1], 'w'), indent=1); print(res)
