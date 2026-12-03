from pathlib import Path
import json, sympy as s
p=Path(__file__).resolve().parent;root=p.parents[2]
f=json.loads((root/'tools/mathharness_vigilode/fixtures/ark4_3_6l2sa_imex.json').read_text());q=s.Rational;z=s.symbols('z');y=s.symbols('y',real=True)
A=s.Matrix([[q(x) for x in r] for r in f['a_imp']]);b=s.Matrix([q(x) for x in f['b']])
u=[]
for i in range(6):u.append(s.cancel((1+z*sum(A[i,j]*u[j] for j in range(i)))/(1-z*A[i,i])))
r=s.factor(1+z*(b.T*s.Matrix(u))[0]);fine=s.factor(r.subs(z,z/2)**2);rich=s.factor((16*fine-r)/15)
def gap(R):
 N,D=s.fraction(R)
 return s.Poly(s.expand((D*D.subs(z,-z)-N*N.subs(z,-z)).subs(z,s.I*y)),y)
g=gap(r);gr=gap(rich);assert g.as_expr()==y**6*(9*y**4-64*y**2+512) or s.expand(g.as_expr()-y**6*(9*y**4-64*y**2+512))==0
assert 64**2-4*9*512<0
# Strict left half plane witness, not merely imaginary boundary.
w=-q(1,1000)+10*s.I
v=s.cancel(rich.subs(z,w)*rich.subs(z,s.conjugate(w)));assert s.im(v)==0 and v>1
for R,k in [(r,4),(fine,4),(rich,5)]:
 assert s.series(R-s.exp(z),z,0,k+1).removeO()==0
 assert s.limit(R,z,-s.oo)==0
assert gr.coeff_monomial(y**6)<0
# exact noncommuting linear stage-block and high readout coefficient word
L=s.Matrix([[-5,1],[0,-3]]);F=s.Matrix([[-1,q(2,5)],[q(7,10),-2]]);assert L*F!=F*L
AE=s.Matrix([[q(x) for x in row] for row in f['a_exp']]);I=s.eye(2)
def step(h,x):
 Y=[]
 for i in range(6):
  v=x+sum((h*(A[i,j]*L+AE[i,j]*F)*Y[j] for j in range(i)),s.zeros(2,1))
  Y.append((I-h*A[i,i]*L).inv()*v)
 return x+sum((h*b[i]*(F+L)*Y[i] for i in range(6)),s.zeros(2,1))
v0=s.Matrix([1,q(7,10)]);h=q(1,8);c=step(h,v0);ff=step(h/2,step(h/2,v0))
high=(16*ff-c)/15
out={'base_R':str(r),'fine_R':str(fine),'rich_R':str(rich),'base_gap_coefficients':list(map(str,g.all_coeffs())),'rich_gap_y6':str(gr.coeff_monomial(y**6)),'strict_lhp_witness':str(w),'rich_abs_squared_exact':str(v),'rich_abs_squared':float(v),'base_scalar_A_L_stable_ideal':True,'fine_inherits_scalar_A_L_stability_ideal':True,'rich_not_A_stable':True,'exact_scalar_orders_through':[4,4,5],'ideal_negative_axis_limits':[0,0,0],'noncommuting_h':float(h),'coarse':list(map(float,c)),'fine':list(map(float,ff)),'rich':list(map(float,high)),'scope':'Exact fixture rational scalar/stage algebra; formal classical order by composition, native f64 differs; no stiff-order theorem.'}
(p/'EXACT.json').write_text(json.dumps(out,indent=2)+'\n');print('EXACT',out['rich_abs_squared'],out['coarse'],out['fine'],out['rich'])
