#!/usr/bin/env python3
"""Independent full block solve + rational Taylor and dual residual identities."""
from fractions import Fraction as F
from pathlib import Path
import json, math, sys, hashlib
P=Path(__file__).resolve().parent
src=P.parent/'N03'/'EXACT_RESULTS.json'; tfile=P.parent/'N03'/'ACTUAL_TABLEAU.json'
data=json.loads(src.read_text()); raw=json.loads(tfile.read_text())
cases={v['id']:v for v in data['cases']}
checks=[]
def ck(name,x):
    assert x,name
    checks.append(name)
def vec(v):return [F(x) for x in v]
def mat(v):return [vec(x) for x in v]
def tr(A):return list(map(list,zip(*A)))
def dot(a,b):return sum((x*y for x,y in zip(a,b)),F(0))
def mv(A,x):return [dot(r,x) for r in A]
def solve(A,b):
    t=[list(row)+[x] for row,x in zip(A,b)];n=len(t)
    for i in range(n):
        q=next(j for j in range(i,n) if t[j][i]);t[i],t[q]=t[q],t[i]
        z=t[i][i];t[i]=[x/z for x in t[i]]
        for j in range(n):
            if j!=i:
                z=t[j][i];t[j]=[x-z*y for x,y in zip(t[j],t[i])]
    return [v[-1] for v in t]
def flat(x):return sum(x,[])
def upper(q):
    x=float(q)
    return math.nextafter(x,math.inf) if F.from_float(x)<q else x
def lower(q):
    x=float(q)
    return math.nextafter(x,-math.inf) if F.from_float(x)>q else x
def enc(x):
    if isinstance(x,F):return str(x)
    if isinstance(x,list):return [enc(y) for y in x]
    if isinstance(x,dict):return {k:enc(v) for k,v in x.items()}
    return x
def run(name):
    c=cases[name];v=c['input']; h=F(v['h']);D=mat(v['D']);L=mat(v['L']);y=vec(v['y0']);kh=mat(v['khat']);s=len(kh);n=len(y)
    affine='J' in v
    if affine:
        tab={k:(mat([[F.from_float(float(x)) for x in r] for r in raw[k]]) if k in ('alpha','gamma_matrix') else vec([F.from_float(float(x)) for x in raw[k]])) for k in ('alpha','gamma_matrix','b','btilde')}
        J=mat(v['J']);offset=vec(v['offset'])
    else:
        tab={k:mat(v[k]) if k in ('alpha','gamma_matrix') else vec(v[k]) for k in ('alpha','gamma_matrix','b','btilde')}
    A,G=tab['alpha'],tab['gamma_matrix']
    def stage_arg(k,i):return [y[q]+sum(A[i][j]*k[j][q] for j in range(i)) for q in range(n)]
    def f(z):return [x+b for x,b in zip(mv(J,z),offset)] if affine else [z[0]**2]
    def rhs(k,i):return [h*(x+sum(G[i][j]*mv(L,k[j])[q] for j in range(i))) for q,x in enumerate(f(stage_arg(k,i)))]
    Yh=[stage_arg(kh,i) for i in range(s)]
    r=flat([[x-z for x,z in zip(rhs(kh,i),mv(D,kh[i]))] for i in range(s)])
    if affine:
        B0=[[F(0) for _ in range(s*n)] for _ in range(s*n)]
        for i in range(s):
            for j in range(i+1):
                for p in range(n):
                    for q in range(n):
                        B0[i*n+p][j*n+q]=D[p][q] if i==j else -h*(A[i][j]*J[p][q]+G[i][j]*L[p][q])
        kf=solve(B0,f(y)*0+[h*x for x in f(y)]*s)
        k=[kf[i*n:(i+1)*n] for i in range(s)]
        ck(name+'_full_block_primal',flat([rhs(k,i) for i in range(s)])==flat([mv(D,z) for z in k]))
    else:
        k=[]
        for i in range(s):k.append(solve(D,rhs(k,i)))
    d=flat([[x-z for x,z in zip(a,b)] for a,b in zip(k,kh)])
    out={}
    # Weighted infinity scales are 1 here; exact same N03 fixture.
    R=vec(c['exact']['argument_radii_direct']) if 'argument_radii_direct' in c['exact'] else None
    for shift in [F(0),F(1,8)]:
        B=[[F(0) for _ in range(s*n)] for _ in range(s*n)]
        for i in range(s):
            Ji=J if affine else [[2*Yh[i][0]]]
            for j in range(i+1):
                for p in range(n):
                    for q in range(n):
                        B[i*n+p][j*n+q]=D[p][q] if i==j else -h*(A[i][j]*(Ji[p][q]+(shift if p==q else 0))+G[i][j]*L[p][q])
        nu=[x-z for x,z in zip(mv(B,d),r)]
        # Independent exact Taylor decomposition: h*(-shift*v + v^2) for scalar quadratic.
        for i in range(s):
            vi=[sum(A[i][j]*d[j*n+q] for j in range(i)) for q in range(n)]
            expected=[h*(-shift*x+(x*x if not affine else 0)) for x in vi]
            ck(name+'_taylor_'+str(shift),nu[i*n:(i+1)*n]==expected)
        for row in ['b','btilde']:
            ell=[F(1),F(-1,2)][:n]; goal=flat([[w*q for q in ell] for w in tab[row]])
            p=solve(tr(B),goal)
            actual=dot(goal,d); center=dot(p,r); correction=dot(p,nu)
            ck(name+'_exact_dual',actual==center+correction)
            pp=[v+F((-1)**i,64) for i,v in enumerate(p)]
            sr=[a-b for a,b in zip(goal,mv(tr(B),pp))]
            mc=dot(pp,r); drem=dot(sr,d); nrem=dot(pp,nu)
            ck(name+'_perturbed_dual',actual==mc+drem+nrem)
            out[row+'_'+str(shift)]={'actual':actual,'center':center,'nonlinear_correction':correction,'perturbed_center':mc,'perturbed_dual_correction':drem,'perturbed_nonlinear_correction':nrem,'actual_lo':lower(actual),'actual_hi':upper(actual)}
            if name=='nonlinear_original_q' and row=='b' and shift==0:
                ck('handoff_center',center==F(6558947,73156608000))
                ck('omitting_H_changes_exact_goal',correction!=0)
            if affine and shift==0:
                ck('omit_dual_residual_mutant',drem!=0 and actual!=mc)
    return out
results={k:run(k) for k in ['affine_h_quarter','conditioning_q_sixteenth','nonlinear_original_q','nonlinear_binary64']}
# Point rounding alone cannot represent the exact pairing.
p=F(1)+F(1,2**54)
ck('pairing_mutant',F.from_float(float(p))!=p)
out={'node':'V03-N05','status':'PASS_EXACT_FINITE','assertions':len(checks),'checks':checks,'cases':results,'inputs':{str(p):hashlib.sha256(p.read_bytes()).hexdigest() for p in [src,tfile]},'scope':'Full rational block transpose solve; finite identity and omission discriminators. Not native solver performance.'}
Path(sys.argv[1]).write_text(json.dumps(enc(out),indent=2)+'\n')
print('EXACT',len(checks),'cases',len(results))
print(json.dumps(enc(results['nonlinear_original_q']['b_0']),indent=2))
