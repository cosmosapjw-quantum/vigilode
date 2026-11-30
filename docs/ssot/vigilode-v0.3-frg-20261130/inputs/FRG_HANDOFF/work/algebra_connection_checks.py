#!/usr/bin/env python3
"""Exact illustrative checks for algebra_connection.md. No floating arithmetic."""
from pathlib import Path
from collections import Counter
import json, sys
import sympy as s

records = []
def check(label, condition, detail=None):
    if not bool(condition):
        raise AssertionError((label, detail))
    records.append({'category': label, 'detail': detail})
def zero_matrix(label, A):
    for i in range(A.rows):
        for j in range(A.cols):
            check(label, s.cancel(A[i,j]) == 0, f'entry({i},{j})')

z, q, x, kap = s.symbols('z q x K')
Bs = [s.Matrix([[-2]]), s.Matrix([[-1,3],[0,-1]]),
      s.Matrix([[-1,1,0],[0,-2,0],[0,0,-3]]),
      s.Matrix([[-1,0,0],[1,-1,0],[0,0,-4]])]
for index,B in enumerate(Bs):
    a = B.charpoly().all_coeffs()
    m = B.rows
    denominator = sum(a[j]*z**j for j in range(m+1))
    numerator = s.zeros(m)
    for r in range(m):
        inner = s.zeros(m)
        for j in range(r+1):
            inner += a[j]*B**(r-j)
        numerator += z**r*inner
    zero_matrix('annihilator_resolvent_polynomial', (s.eye(m)-z*B)*numerator-denominator*s.eye(m))
    zero_matrix('annihilator_resolvent_inverse', (s.eye(m)-z*B).inv()-numerator/denominator)

B1, B2 = Bs[2], Bs[3]
C = s.Matrix([[1,0,0]])
Q = s.Matrix([[1,0,0],[0,1,0]])
barBs = [B[:2,:2] for B in [B1,B2]]
rows = C.col_join(C*B1)
check('observable_row_closure', rows.rank()==2)
for B in [B1,B2]:
    check('observable_row_closure', rows.col_join(rows*B).rank()==2)
check('noncommuting_modes', B1*B2 != B2*B1)
for B,barB in zip([B1,B2],barBs):
    zero_matrix('generator_quotient',Q*B-barB*Q)
    zero_matrix('all_shift_quotient',Q*(s.eye(3)-z*B).inv()-(s.eye(2)-z*barB).inv()*Q)
source_word = (s.eye(3)-q*B2).inv()*(s.eye(3)-z*B1).inv()
target_word = (s.eye(2)-q*barBs[1]).inv()*(s.eye(2)-z*barBs[0]).inv()
zero_matrix('noncommuting_shift_word',Q*source_word-target_word*Q)

# Typed, dimension-changing connection; source mass is singular.
M=s.diag(1,2,0)
L=s.Matrix([[-1,1,0],[0,-2,1],[1,0,-3]])
barM=s.Matrix([[2,0],[0,1]])
barL=s.Matrix([[-1,2],[0,-3]])
P=s.Matrix([[1,0,1],[0,1,0]])
Req=s.Matrix([[1,1,0],[0,0,1]])
D=M-z*L
barD=barM-z*barL
EM=Req*M-barM*P
EL=Req*L-barL*P
ED=EM-z*EL
check('singular_mass_regular_pencil', M.det()==0 and D.det()!=0)
zero_matrix('typed_pencil_connection',P*D.inv()-barD.inv()*Req+barD.inv()*ED*D.inv())
b=s.Matrix([1,2,-1]); barb=s.Matrix([3,-2])
rho=s.Matrix([s.Rational(1,3),s.Rational(-1,5),s.Rational(2,7)])
barrho=s.Matrix([s.Rational(-1,11),s.Rational(3,13)])
uhat=D.inv()*(b-rho)
baruhat=barD.inv()*(barb-barrho)
forcing=Req*b-barb-ED*uhat-Req*rho+barrho
zero_matrix('computed_pencil_connection',P*uhat-baruhat-barD.inv()*forcing)
Csrc=s.Matrix([[1,2,3]]); Cbar=s.Matrix([[2,1]])
zero_matrix('readout_connection',Csrc*uhat-Cbar*baruhat-(Csrc-Cbar*P)*uhat-Cbar*barD.inv()*forcing)

# Fixed nonzero determinant does not bound an operator family.
BK=s.Matrix([[-1,kap],[0,-1]])
inv=(s.eye(2)-BK).inv()
check('determinant_vs_gain', (s.eye(2)-BK).det()==4)
zero_matrix('determinant_vs_gain',inv-s.Matrix([[s.Rational(1,2),kap/4],[0,s.Rational(1,2)]]))

# Finite checks of the explicit domain-closure recurrence.
iterate=x
for n in range(1,9):
    iterate=s.cancel(iterate/(1-iterate))
    check('rational_iterate',s.cancel(iterate-x/(1-n*x))==0, f'n={n}')
    pullback=s.cancel(1/(1-n*x/(1-x)))
    check('denominator_pullback',s.cancel(pullback-(1-x)/(1-(n+1)*x))==0, f'n={n}')

check('guard_fiber_counterexample', s.Integer(1)**2==s.Integer(-1)**2 and (1>0)!=(-1>0))
check('step_memory_counterexample', s.Rational(1,2)!=s.Rational(1,3))
# Same h, current accepted error, but distinct previous errors in a PI rule.
pi=lambda previous: s.Rational(1,2)*s.Rational(1,4)**(-s.Rational(1,2))*s.sqrt(previous)
check('controller_memory_counterexample',pi(s.Integer(1))==1 and pi(s.Rational(1,4))==s.Rational(1,2))

payload={
 'status':'PASS',
 'scope':'Exact symbolic identities and explicitly stated finite examples; not a solver run or general proof certificate.',
 'python':sys.version.split()[0], 'sympy':s.__version__,
 'assertions':len(records),'counts':dict(Counter(r['category'] for r in records)),
 'source_mass_determinant':str(M.det()),'source_pencil_determinant':str(s.factor(D.det())),
 'records':records,
}
out=Path(__file__).with_suffix('.json')
out.write_text(json.dumps(payload,ensure_ascii=False,indent=2)+'\n')
print(json.dumps({k:v for k,v in payload.items() if k!='records'},ensure_ascii=False,indent=2))
