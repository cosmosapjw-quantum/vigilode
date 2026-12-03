from pathlib import Path
import sympy as s,json
p=Path(__file__).resolve().parent
I=s.eye(3);J=s.Matrix([[-2,3,0],[0,-1,2],[0,0,-4]])
a,b=s.Rational(1,4),s.Rational(1,2);W=lambda h:I-h*J
assert W(b).inv()-W(a).inv()==(b-a)*W(b).inv()*J*W(a).inv()
K=J+s.Matrix([[0,0,1],[0,0,0],[0,0,0]])
assert (I-b*K).inv()-W(a).inv()==(I-b*K).inv()*(b*K-a*J)*W(a).inv()
v=s.Matrix([1,2,3]);Z=s.Matrix.hstack(v,J*v)
C=W(a)*Z;assert (1-b/a)*Z+(b/a)*C==W(b)*Z
assert s.Matrix.hstack(v,W(a)*v,(W(a)**2)*v).rank()==s.Matrix.hstack(v,J*v,J**2*v).rank()==3
# distinct physical Krylov spans under right PC, same rhs and different operators
J2=s.diag(-1,-2,-3);u=s.Matrix([1,1,1]);P1=s.eye(3);P2=s.diag(1,2,4)
Q1=s.Matrix.hstack(u,(s.eye(3)-a*J2)*P1.inv()*u)
Q2=s.Matrix.hstack(u,(s.eye(3)-b*J2)*P2.inv()*u)
assert Q1.rank()==Q2.rank()==2 and s.Matrix.hstack(Q1,Q2).rank()==3
# stale image witness even when old and new shifts equal
V=s.Matrix([0,0,1]);old=W(a)*V;new=(I-a*K)*V
assert old!=new and (old-new).norm()>0
M=s.Matrix([[-1,100],[0,-1]]);res=(s.eye(2)-M).inv()
assert res==s.Matrix([[s.Rational(1,2),25],[0,s.Rational(1,2)]])
assert (s.eye(2)-s.Rational(1,2)*s.diag(2,-1)).det()==0
# existing Cayley transform factor identity, expressed in z units
z,zp=s.Integer(3),s.Integer(2);P=zp*I-J;Wz=z*I-J
omega=2*zp/(z+zp);k=(z-zp)/(z+zp);Cay=2*zp*P.inv()-I
assert I-omega*P.inv()*Wz==-k*Cay
out={'resolvent_identity':True,'changed_J_identity':True,'affine_transport_identity':True,'nonzero_shift_krylov_rank':3,'right_pc_rank_each':2,'right_pc_union_rank':3,'stale_image_difference':str(old-new),'nonnormal_resolvent':str(res),'singular_target':True,'cayley_factor_identity':True,'scope':'exact finite witnesses and algebra; not an inverse certificate'}
(p/'EXACT.json').write_text(json.dumps(out,indent=2)+'\n');print(json.dumps(out,indent=2))
