#!/usr/bin/env python3
"""Independent N02 R6 check: symbolic expansion and solve-then-subtract."""
import json
import sympy as s

h, ga, g, c = s.symbols("h gamma g Gamma0")
mt = s.Matrix(2, 2, s.symbols("mt0:4"))
mu = s.Matrix(2, 2, s.symbols("mu0:4"))
lt = s.Matrix(2, 2, s.symbols("lt0:4"))
lu = s.Matrix(2, 2, s.symbols("lu0:4"))
k = s.Matrix(s.symbols("k0:2"))
p = s.Matrix(s.symbols("p0:2"))
f = s.Matrix(s.symbols("f0:2"))
u = s.Matrix(s.symbols("u0:2"))
ft = s.Matrix(s.symbols("ft0:2"))
ut = s.Matrix(s.symbols("ut0:2"))
target = h*f + h*h*g*ft + h*c*lt*p - (mt-h*ga*lt)*k
used = h*u + h*h*g*ut + h*c*lu*p - (mu-h*ga*lu)*k
proposed = h*(f-u) + h*h*g*(ft-ut) + h*(lt-lu)*(c*p+ga*k) - (mt-mu)*k
symbolic_zero = [s.expand(x) for x in target-used-proposed]
assert symbolic_zero == [0, 0]

D = s.Matrix([[s.Rational(19,8),s.Rational(13,48)],[-s.Rational(1,32),s.Rational(1,4)]])
b = s.Matrix([s.Rational(93,160),-s.Rational(2633,5760)])
candidate = s.Matrix([s.Rational(2,7),s.Rational(3,11)])
# Solve first, then subtract: not the root oracle's inverse-times-residual construction.
exact_solution = D.inv()*b
correction = exact_solution-candidate
residual = b-D*candidate
assert D*correction == residual
assert list(correction) == [s.Rational(37567,233100),-s.Rational(62434,30525)]
S = s.diag(2,3)
Q = s.diag(5,7)
scaled_inverse = S.inv()*D.inv()*Q
row_sums = [sum(abs(x) for x in scaled_inverse.row(i)) for i in range(2)]
assert row_sums == [s.Rational(2416,925),s.Rational(8592,925)]
assert D.det() == s.Rational(925,1536)
result = {
    "node":"V03-N02",
    "reviewer":"/root/review_n02",
    "kind":"independent_symbolic_derivation_and_finite_check",
    "symbolic_difference":[str(x) for x in symbolic_zero],
    "correction_solve_then_subtract":[str(x) for x in correction],
    "residual":[str(x) for x in residual],
    "correction_equation_difference":[str(x) for x in D*correction-residual],
    "pencil_determinant":str(D.det()),
    "two_space_inverse_row_sums":[str(x) for x in row_sums],
    "status":"PASS_SCOPED",
    "scope":"Fixed t,y,h and common candidate stages/coefficient arrays; correction bound additionally assumes actual-shift D nonsingular and positive frozen scales. No DAE flow/order/f64 enclosure or runtime implementation claim.",
    "sympy_version":s.__version__,
}
print(json.dumps(result,indent=2))
