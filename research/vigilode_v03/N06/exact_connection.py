#!/usr/bin/env python3
from pathlib import Path
import sympy as s, json, math, hashlib, sys, time
Q=s.Rational
checks=[]
def ck(n,v):
    assert bool(v),n
    checks.append(n)
def zero(n,A):
    for i in range(A.rows):
        for j in range(A.cols):ck(n,s.cancel(A[i,j])==0)
def arr(A):return [[str(x) for x in row] for row in A.tolist()]
def v(A):return [str(x) for x in A]
def pair(q):
    f=float(q);b=Q(f)
    return [math.nextafter(f,-math.inf) if b>q else f,math.nextafter(f,math.inf) if b<q else f]
M=s.diag(1,2,0);L=s.Matrix([[-1,1,0],[0,-2,1],[1,0,-3]])
Mb=s.diag(2,1);Lb=s.Matrix([[-1,2],[0,-3]])
P=s.Matrix([[1,0,1],[0,1,0]]);U=s.Matrix([[1,1,0],[0,0,1]])
C=s.Matrix([[1,2,3]]);Cb=s.Matrix([[2,1]]);b=s.Matrix([1,2,-1]);bb=s.Matrix([3,-2])
z=s.symbols('z');D=M-z*L;Db=Mb-z*Lb;EM=U*M-Mb*P;EL=U*L-Lb*P;ED=EM-z*EL
ck('singular_mass_regular',M.det()==0 and D.det()!=0 and Db.det()!=0)
zero('operator_resolvent',P*D.inv()-Db.inv()*U+Db.inv()*ED*D.inv())
zero('defect_decomposition',U*D-Db*P-ED)
cases=[]
for shift in [Q(1,2),Q(1,4),Q(1,8)]:
    d=D.subs(z,shift);db=Db.subs(z,shift);ed=ED.subs(z,shift)
    rho=s.Matrix([Q(1,3),-Q(1,5),Q(2,7)]);rb=s.Matrix([-Q(1,11),Q(3,13)])
    xr=d.inv()*(b-rho);yr=db.inv()*(bb-rb)
    for mode in ['rational','represented_binary64']:
        x=xr if mode=='rational' else xr.applyfunc(lambda a:Q(float(a)))
        y=yr if mode=='rational' else yr.applyfunc(lambda a:Q(float(a)))
        r=b-d*x;rr=bb-db*y
        F=U*b-bb-ed*x-U*r+rr;delta=P*x-y;gap=C*x-Cb*y; mismatch=(C-Cb*P)*x
        zero('computed_vector',db*delta-F);zero('physical_readout',gap-mismatch-Cb*db.inv()*F)
        ck('wrong_residual_sign',db*delta!=U*b-bb-ed*x+U*r-rr)
        ck('P_instead_of_U',db*delta!=P*b-bb-(P*d-db*P)*x-P*r+rr) if False else ck('P_U_distinct',P!=U)
        # Consistent substitution P for U cancels algebraically; a mixed substitution does not.
        ck('mixed_map_mutant',db*delta!=P*b-bb-ed*x-U*r+rr)
        ck('omit_readout',gap!=Cb*delta)
        cases.append({'z':str(shift),'mode':mode,'det_D':str(d.det()),'det_Dbar':str(db.det()),'x':v(x),'y':v(y),'x_f64':list(map(float,x)),'y_f64':list(map(float,y)),'rho':v(r),'rho_bar':v(rr),'EM':arr(EM),'EL':arr(EL),'ED':arr(ed),'forcing':v(F),'delta':v(delta),'readout':str(gap[0]),'readout_mismatch':str(mismatch[0]),'readout_f64_interval':pair(gap[0]),'delta_f64_interval':[pair(a) for a in delta]})
B=s.Matrix([[-2,1],[0,-3]]);V=s.Matrix([[1],[0]]);W=s.Matrix([[1,0]]);H=s.Matrix([[-2]])
b0=s.Matrix([1,1]);d=s.eye(2)-Q(1,2)*B;db=s.eye(1)-Q(1,2)*H;yb=db.inv()*W*b0;x=V*yb
off=(s.eye(2)-V*W)*b0;r=b0-d*x
zero('image_invariance',B*V-V*H);zero('left_inverse',W*V-s.eye(1));ck('not_quotient',W*B-H*W!=s.zeros(1,2));ck('off_image',off!=s.zeros(2,1));zero('full_residual_equals_off_image',r-off);zero('projected_zero',W*r);ck('computed_gap_zero_but_solution_error',W*x-yb==s.zeros(1,1) and (W*d.inv()*b0-yb)[0]==Q(1,10))
ck('pole_at_zero',D.subs(z,0).det()==0)
out={'status':'PASS_EXACT_FINITE','assertions':len(checks),'checks':checks,'det_D_polynomial':str(s.factor(D.det())),'cases':cases,'projection':{'B':arr(B),'V':arr(V),'W':arr(W),'H':arr(H),'off_image_rhs':v(off),'full_residual':v(r),'quotient_defect':arr(W*B-H*W),'true_goal_error':'1/10'},'scope':'Exact finite algebra and symbolic resolvent identity; not DAE flow/solver certification. P/U substitution can cancel if consistently applied; their typed ports remain distinct.'}
Path(sys.argv[1]).write_text(json.dumps(out,indent=2)+'\n')
print('EXACT',len(checks), 'cases',len(cases), 'det',out['det_D_polynomial'])
print(json.dumps(cases[0],indent=2))
