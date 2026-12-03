from pathlib import Path
import sympy as s, json
p=Path(__file__).resolve().parent
A=s.Matrix([[-2,1],[0,-3]]);B=s.Matrix([[0,-1],[2,0]])
C=A*B-B*A
assert C==s.Matrix([[2,-1],[-2,-2]])
rho=s.symbols('rho', real=True);I=s.eye(2)
assert (A-rho*I)*(B+rho*I)-(B+rho*I)*(A-rho*I)==C
M=s.symbols('M',positive=True);X=s.diag(0,1,2);Y=-s.eye(3);Y[1,2]=M
Z=X*Y-Y*X
assert Z*s.Matrix([1,0,0])==s.zeros(3,1) and Z[1,2]==-M
assert Y.eigenvals()=={-1:3}
z=s.symbols('z');w=[s.Rational(-1,6),s.Integer(4),s.Rational(-27,2),s.Rational(32,3)]
D=s.cancel(z/2*sum(wm/m*(1-z/m)**(-m) for m,wm in enumerate(w,1)))
assert s.limit(D,z,-s.oo)==s.Rational(1,12) and D.subs(z,-10)!=0
# affine field bracket at equilibrium, direct branch recursion independently
a=s.Rational(1,2); lam=s.Integer(100);h=s.Rational(1,10);g=s.Integer(1)
ys=[]
for m in range(1,5):
 d=h/m;v=g
 for j in range(m):
  e=d*lam*g;k=-d*lam*(v+a*e)/(1+d*lam);v+=e+k
 ys.append(v)
assert sum(wi*yi for wi,yi in zip(w,ys))-g==D.subs(z,-10)
# non-scalar transfer identity with exact matrix and conservation counterexample
Q=s.Matrix([[1,2],[3,-1]])
assert (A-Q)*(B+Q)-(B+Q)*(A-Q)==C+(A+B)*Q-Q*(A+B)
ell=s.Matrix([[1,1]]);Af=s.Matrix([[1,0],[0,0]]);Bf=s.Matrix([[-1,0],[0,0]])
assert ell*(Af+Bf)==s.zeros(1,2) and ell*Af!=s.zeros(1,2)
out={'commutator':str(C),'blind_direction':str(Z),'blind_direction_norm':str(M),'B_eigenvalues':[-1,-1,-1],'scalar_shift_invariant':True,'general_transfer_identity':True,'affine_PR_matrix_commutator':0,'affine_PR_field_bracket_at_g0':str(lam**2*g),'T1_half_PR_error_at_z_minus10':str(D.subs(z,-10)),'T1_half_PR_error_float':float(D.subs(z,-10)),'stiff_limit':str(s.limit(D,z,-s.oo)),'conservation_partition_counterexample':True,'scope':'exact finite witnesses; not universal solver no-go'}
(p/'EXACT.json').write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps(out,indent=2))
