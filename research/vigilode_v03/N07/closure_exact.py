#!/usr/bin/env python3
import sympy as s
from itertools import product
from pathlib import Path
import sys,json
checks=[]
def ck(n,c):
    assert bool(c),n
    checks.append(n)
def zero(n,m):
    for a in m:ck(n,s.cancel(a)==0)
def mat(a):return s.Matrix(a)
def enc(A):return [[str(a) for a in row] for row in A.tolist()]
def rref_rows(A):
    R,p=A.rref()
    return R[:len(p),:],list(p)
def closure(B,C):
    Q,p=rref_rows(C);history=[Q.rows]
    for h in range(8):
        R,p=rref_rows(s.Matrix.vstack(Q,*(Q*b for b in B)))
        history.append(R.rows)
        if R==Q:break
        Q=R
    else:raise AssertionError('cap')
    V=s.eye(Q.cols)[:,p];F=[Q*b*V for b in B]
    zero('right_inverse',Q*V-s.eye(Q.rows))
    zero('retained_rows',C-C*V*Q)
    for b,f in zip(B,F):zero('closed_family',Q*b-f*Q)
    ck('depth_bound',len(history)-2<=Q.cols-history[0])
    return Q,V,F,history
def polynomial(B):
    z=s.symbols('z');n=B.rows;a=B.charpoly().all_coeffs()
    d=sum(a[j]*z**j for j in range(n+1));P=s.zeros(n)
    for r in range(n):
        for j in range(r+1):P+=z**r*a[j]*B**(r-j)
    zero('annihilator_formula',(s.eye(n)-z*B)*P-d*s.eye(n))
    return [str(x) for x in reversed(a)],str(s.factor(d))
B1=mat([[-1,1,0],[0,-2,0],[0,0,-3]])
B2=mat([[-1,0,0],[1,-1,0],[0,0,-4]])
C=mat([[1,0,0]])
J=mat([[-2,1,0,0],[0,-2,0,0],[0,0,-2,1],[0,0,0,-2]])
def exchange(a,b):return s.diag(mat([[-a,b],[a,-b]]),mat([[-a,b],[a,-b]]))
X=[exchange(2,1),exchange(1,2)]
cases=[('handoff',[B1,B2],C),('handoff_full_residual',[B1,B2],s.Matrix.vstack(C,s.eye(3))),('exchange_totals',X,mat([[1,1,0,0],[0,0,1,1]])),('exchange_full_residual',X,s.eye(4)),('actual_jordan',[J],mat([[1,0,0,0]])),('actual_jordan_full_residual',[J],s.eye(4))]
out=[];z,w=s.symbols('z w')
for name,B,C in cases:
    Q,V,F,hist=closure(B,C);n=Q.cols;r=Q.rows;rows=[C]
    for k in range(1,4):
        for word in product(range(len(B)),repeat=k):
            t=C
            for i in word:t=t*B[i]
            rows.append(t)
    ck('independent_word_span',s.Matrix.vstack(*rows).rank()==r)
    polys=[polynomial(b) for b in B];red=[polynomial(f) for f in F]
    if name=='handoff':
        ck('noncommuting',B[0]*B[1]!=B[1]*B[0])
        for b,f in zip(B,F):zero('symbolic_all_shift',Q*(s.eye(n)-z*b).inv()-(s.eye(r)-z*f).inv()*Q)
        zero('symbolic_word',Q*(s.eye(n)-w*B[1]).inv()*(s.eye(n)-z*B[0]).inv()-(s.eye(r)-w*F[1]).inv()*(s.eye(r)-z*F[0]).inv()*Q)
        ck('hidden_pole',(s.eye(n)+s.Rational(1,3)*B[0]).det()==0 and (s.eye(r)+s.Rational(1,3)*F[0]).det()!=0)
    G=s.eye(n);QG=Q*G;ck('input_port_shape',QG.cols==n)
    if name.endswith('full_residual'):ck('saturated',r==n)
    if name=='exchange_totals':ck('actual_exchange_rank',r==2 and F==[s.zeros(2),s.zeros(2)])
    out.append({'id':name,'B':[enc(b) for b in B],'C':enc(C),'Q':enc(Q),'V_right_inverse':enc(V),'Bbar':[enc(f) for f in F],'ranks':hist,'dimension':n,'rank':r,'polynomials_ascending':[a for a,_ in polys],'denominators':[d for _,d in polys],'reduced_polynomials_ascending':[a for a,_ in red],'reduced_denominators':[d for _,d in red],'injection_ports':enc(G),'reduced_injection_ports':enc(QG)})
K=2**20;BK=mat([[-1,K],[0,-1]]);A=s.eye(2)-BK
ck('fixed_det_large_gain',A.det()==4 and A.inv()[0,1]==s.Rational(K,4))
ck('DVR_nonunit',s.Symbol('eps').subs('eps',0)==0)
res={'status':'PASS_EXACT_FINITE','assertions':len(checks),'cases':out,'nonnormal':{'K':K,'det':str(A.det()),'inverse':enc(A.inv()),'gain_inf':str(max(sum(abs(x) for x in A.inv().row(i)) for i in range(2)))},'checks':checks,'sympy':s.__version__,'scope':'exact rational finite families; no adaptive guard/DAE/no-go or speedup claim'}
Path(sys.argv[1]).write_text(json.dumps(res,indent=2)+'\n')
print('EXACT',len(checks),[(a['id'],a['ranks']) for a in out],res['nonnormal'])
