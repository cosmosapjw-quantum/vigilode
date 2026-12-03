from pathlib import Path
import json,sympy as s
p=Path(__file__).resolve().parent
L=s.Matrix([[-4,2,0,s.Rational(1,2)],[1,-3,2,0],[0,s.Rational(1,2),-4,1],[s.Rational(3,4),0,1,-3]])
sigma=s.Rational(3,10);W=s.eye(4)-sigma*L
U=s.zeros(4,2);V=s.zeros(4,2);U[0,0]=-sigma*L[0,3];U[3,1]=-sigma*L[3,0];V[3,0]=1;V[0,1]=1
A=W-U*V.T;S=s.eye(2)+V.T*A.inv()*U
R=A.inv()-A.inv()*U*S.inv()*V.T*A.inv()
assert R==W.inv()
Q=A.row_join(U).col_join((-V.T).row_join(s.eye(2)))
b=s.Matrix([1,-2,3,s.Rational(1,2)])
assert (Q.inv()*b.col_join(s.zeros(2,1)))[:4]==list(R*b)
wrong=A-U*V.T;assert wrong!=W and b-W*wrong.inv()*b!=s.zeros(4,1)
singA=s.eye(2);singU=s.Matrix([[1],[0]]);singV=s.Matrix([[-1],[0]])
assert singA.det()!=0 and (s.eye(1)+singV.T*singA.inv()*singU).det()==0
N=s.Matrix([[-1,100],[0,-1]]);assert (s.eye(2)-N).inv()==s.Matrix([[s.Rational(1,2),25],[0,s.Rational(1,2)]])
C=s.Matrix([[1],[0]]);rhs=s.Matrix([0,1]);assert C.T*rhs==s.zeros(1,1) and (rhs-C*C.T*rhs).norm()==rhs.norm()
out={'asymmetric_cyclic_inverse_exact':True,'augmented_restriction_exact':True,'wrong_corner_sign_residual_nonzero':True,'singular_schur_counterexample':True,'nonnormal_resolvent':'[[1/2,25],[0,1/2]]','orthogonal_inherited_complement_ratio':1,'scope':'exact finite algebra, no binary64 error enclosure'}
(p/'EXACT.json').write_text(json.dumps(out,indent=2)+'\n');print(out)
