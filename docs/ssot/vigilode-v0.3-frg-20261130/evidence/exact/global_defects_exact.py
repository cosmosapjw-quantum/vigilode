#!/usr/bin/env python3
"""Exact finite fixtures for stage-to-goal bridge; no floating experiments."""
from pathlib import Path
import json, sys
import sympy as s
Q=s.Rational
records=[]
def ck(name, condition, **data):
    assert bool(condition), name
    records.append({'name':name,'status':'passed',**{k:str(v) for k,v in data.items()}})

# Nonlinear three-stage scalar Rosenbrock-family fixture in K coordinates.
h=Q(1,2); L=Q(-2); D=Q(2); y=Q(1,3)
alpha=s.Matrix([[0,0,0],[Q(1,2),0,0],[Q(-1,3),Q(2,3),0]])
Gamma=s.Matrix([[1,0,0],[Q(1,3),1,0],[Q(-1,4),Q(1,5),1]])
b=s.Matrix([[Q(1,6),Q(2,3),Q(1,6)]])
bt=s.Matrix([[Q(1,4),Q(-1,2),Q(1,4)]])
kh=s.Matrix([Q(1,40),Q(1,35),Q(1,50)])
k=[]; Yh=[]; r=[]; radii=[]; argument_radii=[]; nu=[]
for i in range(3):
    Yi=y+sum(alpha[i,j]*k[j] for j in range(i))
    Yhi=y+sum(alpha[i,j]*kh[j] for j in range(i))
    ki=(h*Yi**2+h*L*sum(Gamma[i,j]*k[j] for j in range(i)))/D
    ri=h*Yhi**2+h*L*sum(Gamma[i,j]*kh[j] for j in range(i))-D*kh[i]
    Ri=sum(abs(alpha[i,j])*radii[j] for j in range(i))
    Ji=2*(abs(Yhi)+Ri)
    betas=[h*(abs(alpha[i,j])*Ji+abs(Gamma[i,j])*abs(L)) for j in range(i)]
    ai=(abs(ri)+sum(betas[j]*radii[j] for j in range(i)))/D
    k.append(ki);Yh.append(Yhi);r.append(ri);radii.append(ai);argument_radii.append(Ri)
    ck(f'stage_radius_{i}',abs(ki-kh[i])<=ai,actual=abs(ki-kh[i]),bound=ai)
k=s.Matrix(k); d=k-kh; r=s.Matrix(r)
B=s.eye(3)*D
for i in range(3):
    vi=sum(alpha[i,j]*d[j] for j in range(i))
    ni=h*vi**2
    nu.append(ni)
    ck(f'taylor_radius_{i}',abs(ni)<=h*argument_radii[i]**2)
    for j in range(i):B[i,j]=-h*(alpha[i,j]*2*Yh[i]+Gamma[i,j]*L)
nu=s.Matrix(nu)
ck('linearized_block_identity',B*d==r+nu)
for label,C in [('main',b),('embedded',bt)]:
    psi=B.T.inv()*C.T
    exact=(C*d)[0]
    first=(psi.T*r)[0]
    second=(psi.T*nu)[0]
    bound=sum(abs(psi[i])*h*argument_radii[i]**2 for i in range(3))
    ck(label+'_signed_identity',exact==first+second,exact=exact,first=first,remainder=second)
    ck(label+'_nonlinear_remainder_bound',abs(exact-first)<=bound,bound=bound)
    p=psi+s.Matrix([Q(1,100),Q(-1,70),Q(1,80)])
    dual_res=C.T-B.T*p
    central=(p.T*r)[0]
    correction=(p.T*nu+dual_res.T*d)[0]
    remainder_bound=sum(abs(p[i])*h*argument_radii[i]**2+abs(dual_res[i])*radii[i] for i in range(3))
    ck(label+'_inexact_adjoint_identity',exact==central+correction)
    ck(label+'_inexact_adjoint_bound',abs(exact-central)<=remainder_bound)

# Three-step nonlinear map fixture, with nonlinear terminal readout.
x=s.symbols('x')
F=[x+x*x/4,(2*x+x*x)/3,(x+x*x)/2]
Y=[Q(1,4)]; U=[Q(1,5)]; inject=[Q(1,100),Q(-1,80),Q(1,120)]
Bs=[]; Rs=[]
for n in range(3):
    Bs.append(s.diff(F[n],x).subs(x,Y[n]))
    U.append(F[n].subs(x,U[n]))
    Y.append(F[n].subs(x,Y[n])-inject[n])
e=[U[i]-Y[i] for i in range(4)]
for n in range(3):
    rn=s.expand(F[n].subs(x,U[n])-F[n].subs(x,Y[n])-Bs[n]*e[n])
    Rs.append(rn)
    ck(f'global_recurrence_{n}',e[n+1]==Bs[n]*e[n]+inject[n]+rn)
J=x*x+2*x
c=s.diff(J,x).subs(x,Y[-1])
lam=[0]*4;lam[3]=c
for n in range(2,-1,-1):lam[n]=Bs[n]*lam[n+1]
Jdiff=s.expand(J.subs(x,U[-1])-J.subs(x,Y[-1]))
central=lam[0]*e[0]+sum(lam[n+1]*inject[n] for n in range(3))
remainder=sum(lam[n+1]*Rs[n] for n in range(3))+e[-1]**2
ck('nonlinear_global_goal_identity',Jdiff==central+remainder,goal_difference=Jdiff)
p=[lam[n]+Q((-1)**n,n+11) for n in range(4)]
dual=[Bs[n]*p[n+1]-p[n] for n in range(3)]
terminal_mismatch=c-p[-1]
rhs=p[0]*e[0]+sum(p[n+1]*(inject[n]+Rs[n])+dual[n]*e[n] for n in range(3))+terminal_mismatch*e[-1]+e[-1]**2
ck('nonlinear_global_inexact_adjoint',Jdiff==rhs)

# Embedded estimator is a distinct quantity from flow error.
t=s.symbols('t')
f=t*(1-t)
heun=(f.subs(t,0)+f.subs(t,1))/2; euler=f.subs(t,0)
flow=s.integrate(f,(t,0,1))
ck('embedded_zero_with_nonzero_lte',heun-euler==0 and flow-heun==Q(1,6),flow=flow,main=heun,embedded=heun-euler)
# Omitting nonlinear remainder changes an observable.
ck('linearized_goal_is_not_exact_in_nonlinear_fixture',Jdiff!=central)

out={'status':'passed','assertions':len(records),'coefficient_domain':'Q, symbolic exact arithmetic','python':sys.version.split()[0],'sympy':s.__version__,'non_claim':'Finite fixtures do not prove general theorems or validate VigilODE implementation.','records':records}
path=Path('work/global_defects_run/result.json');path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(out,indent=2)+'\n')
print(json.dumps({'status':out['status'],'assertions':len(records),'result':str(path)}))
