"""Exact polynomial root isolation and rational interval sign certification."""
import sympy as s,json,pathlib
P=pathlib.Path(__file__).resolve().parent
g,z,x=s.symbols('g z x',real=True)
D=5
coeff=[s.expand(sum(s.binomial(D,j)*(-g)**j/s.factorial(k-j) for j in range(k+1))) for k in range(D+1)]
eq=s.Poly(120*coeff[5],g)
assert eq.as_expr()==1-25*g+200*g**2-600*g**3+600*g**4-120*g**5
p=sum(coeff[k]*z**k for k in range(5))
defect=s.Poly(s.expand((1+g*g*x*x)**5-p.subs(z,s.I*x)*p.subs(z,-s.I*x)),x)
assert all(defect.nth(i)==0 for i in range(11) if i not in [6,8,10])
a,b,c=[s.Poly(defect.nth(i),g) for i in [6,8,10]]
disc=s.Poly(b.as_expr()**2-4*a.as_expr()*c.as_expr(),g)
def mul(u,v):
 vals=[a*b for a in u for b in v]
 return min(vals),max(vals)
def horner(poly,iv):
 q=(s.S.Zero,s.S.Zero)
 for k in poly.all_coeffs():
  lo,hi=mul(q,iv);q=(lo+k,hi+k)
 return q
def sg(iv):
 if iv[0]>0:return 1
 if iv[1]<0:return -1
 return 0
rows=[]
roots=eq.intervals(eps=s.Rational(1,10**30))
assert len(roots)==5 and all(mult==1 and iv[0]>0 for iv,mult in roots)
for iv,_ in roots:
 # reduce modulo eq for conditioning; remains exact at algebraic root.
 bounds=[horner(pol.rem(eq),iv) for pol in [a,b,c,disc]]
 signs=list(map(sg,bounds));sa,sb,sc,sd=signs
 assert sc==1 and all(signs)
 if sa<0: verdict='FAIL_NEGATIVE_NEAR_ZERO'
 elif sb>0: verdict='PASS_NONNEGATIVE_QUADRATIC'
 elif sd>0: verdict='FAIL_NEGATIVE_AT_POSITIVE_MINIMUM'
 elif sd<0: verdict='PASS_POSITIVE_QUADRATIC'
 else: raise AssertionError(signs)
 row=dict(root_interval=[str(v) for v in iv],gamma=float(sum(iv)/2),coefficients=[float(sum(q)/2) for q in bounds],signs=signs,exact_intervals=[[str(v) for v in q] for q in bounds],verdict=verdict)
 rows.append(row);print(row['gamma'],row['coefficients'],row['signs'],verdict)
assert [r['verdict'].startswith('PASS') for r in rows]==[False,False,True,False,False]
out={'scope':'one-step common positive shift depth<=5 exact linear test fifth order L stability; necessary scalar screen, not nonlinear tableau existence','gamma_polynomial':str(eq.as_expr()),'numerator_coefficients':[str(v) for v in coeff[:5]],'imaginary_boundary_defect':'x^6*(a+b*x^2+c*x^4)','a':str(a.as_expr()),'b':str(b.as_expr()),'c':str(c.as_expr()),'discriminant':str(disc.as_expr()),'rows':rows,'candidate_gamma':rows[2]['gamma'],'method':'exact rational root intervals and Horner enclosure at algebraic root, polynomial remainder mod gamma polynomial; maximum modulus on left half plane'}
(P/'DEPTH5_ROOTS.json').write_text(json.dumps(out,indent=2)+'\n')
