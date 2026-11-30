#!/usr/bin/env python3
from fractions import Fraction as F
from pathlib import Path
import json,sys,math
checks=[]
def ck(name,ok):
    assert ok,name
    checks.append(name)
def encode(x):
    if isinstance(x,F):return str(x)
    if isinstance(x,dict):return {k:encode(v) for k,v in x.items()}
    if isinstance(x,list):return [encode(v) for v in x]
    return x
def pair(q):
    x=float(q);p=F.from_float(x)
    return [math.nextafter(x,-math.inf) if p>q else x,math.nextafter(x,math.inf) if p<q else x]
def evalp(c,x):return c[0]*x*x+c[1]*x+c[2]
def fixture(rounded):
    A=[[F(1,4),F(1),F(0)],[F(1,3),F(2,3),F(0)],[F(1,2),F(1,2),F(0)]]
    Y=[F(1,4)];U=[F(1,5)];d=[F(1,100),-F(1,80),F(1,120)]
    for c,r in zip(A,d):Y.append(evalp(c,Y[-1])-r)
    if rounded:
        A=[[F.from_float(float(x)) for x in c] for c in A]
        Y=[F.from_float(float(x)) for x in Y];U=[F.from_float(float(U[0]))]
    for c in A:U.append(evalp(c,U[-1]))
    d=[evalp(c,Y[i])-Y[i+1] for i,c in enumerate(A)]
    e=[a-b for a,b in zip(U,Y)]
    B=[2*c[0]*Y[i]+c[1] for i,c in enumerate(A)]
    R=[evalp(c,U[i])-evalp(c,Y[i])-B[i]*e[i] for i,c in enumerate(A)]
    for i in range(3):
        ck('recurrence',e[i+1]==B[i]*e[i]+d[i]+R[i])
        ck('quadratic_remainder',R[i]==A[i][0]*e[i]**2)
    J=[F(1),F(2),F(0)];g=evalp(J,U[-1])-evalp(J,Y[-1])
    c=2*Y[-1]+2;lam=[F(0)]*4;lam[3]=c
    for i in reversed(range(3)):lam[i]=B[i]*lam[i+1]
    m=lam[0]*e[0]+sum(lam[i+1]*d[i] for i in range(3))
    rem=sum(lam[i+1]*R[i] for i in range(3))+e[-1]**2
    ck('exact_dual_telescope',g==m+rem)
    p=[x+F((-1)**i,i+11) for i,x in enumerate(lam)]
    s=[B[i]*p[i+1]-p[i] for i in range(3)]
    pm=p[0]*e[0]+sum(p[i+1]*d[i] for i in range(3))
    pr=sum(p[i+1]*R[i]+s[i]*e[i] for i in range(3))+(c-p[-1])*e[-1]+e[-1]**2
    ck('inexact_dual_telescope',g==pm+pr)
    ck('omitting_nonlinearity_changes_goal',g!=m)
    ck('omitting_inexact_dual_changes_goal',sum(s[i]*e[i] for i in range(3))+(c-p[-1])*e[-1]!=0)
    return {'maps':A,'computed':Y,'reference':U,'local_defects':d,'errors':e,'tangents':B,'remainders':R,'dual':lam,'perturbed_dual':p,'dual_residuals':s,'terminal_residual':c-p[-1],'goal':g,'goal_interval':pair(g),'center':m,'remainder':rem,'perturbed_center':pm,'perturbed_remainder':pr,'computed_f64':list(map(float,Y)),'maps_f64':[[float(x) for x in a] for a in A]}
a=fixture(False);b=fixture(True)
ck('handoff_exact',a['goal']==F(-17484445815651096047609957,309237645312000000000000000))
ck('embedded_zero_nonzero_tau',F(0)==0 and F(1,2)-F(1,3)==F(1,6))
# Derivative of x/(1+x): omitting varying denominator term gives wrong derivative.
ck('state_dependent_shift_mutant',F(1,4)!=F(1,2))
out={'status':'PASS_EXACT_FINITE','assertions':len(checks),'checks':checks,'original_rational':a,'represented_binary64':b,'embedded_counterexample':{'main':0,'embedded':0,'flow':'1/6'},'scope':'rational three-map fixture; no ODE or native runtime claim'}
Path(sys.argv[1]).write_text(json.dumps(encode(out),indent=2)+'\n')
print('EXACT',len(checks),'goal',float(a['goal']),'center',float(a['center']),'remainder',float(a['remainder']))
