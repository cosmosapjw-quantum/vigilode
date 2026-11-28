from pathlib import Path
import json,time,sys
import numpy as np
from scipy.optimize import least_squares
from construct import T,IX,black,density,CHAIN,size
P=Path(__file__).resolve().parent
root=P.parent.parent
old=root/'research/production_loop_20261116/level_tableau/candidates'
rng=np.random.default_rng(20261129)
layouts=[[1,1,2,1,1],[1,2,2,1,1],[1,2,2,2,1],[1,1,2,2,2],[1,2,2,2,2,1]]
target=np.array([0 if black(t) else 1/density(t) for t in T]);low=np.array([size(t)<=4 for t in T])
def vm(A,L):
 v=[]
 for t in T:
  if t[0]:u=L@v[IX[t[1][0]]]
  else:
   u=np.ones(A.shape[0],dtype=A.dtype)
   for c in t[1]:u*=A@v[IX[c]]
  v.append(u)
 return np.array(v)
out=P/'COMPACT_SEARCH.jsonl'
with out.open('w') as f:
 for widths in layouts:
  lev=np.repeat(np.arange(len(widths)),widths);n=len(lev);ix=np.where(lev[:,None]>lev[None,:]);m=len(ix[0]);gamma=.2780538411364523 if len(widths)==5 else .3341423670680504
  def unpack(x):
   A=np.zeros((n,n),dtype=x.dtype);L=np.eye(n,dtype=x.dtype);A[ix]=x[:m];L[ix]=x[m:2*m];return A,L,x[2*m:]
  def fun(x):
   A,L,b=unpack(x);r=vm(A,L)@b-target
   # depth6 needs extra stiff-limit condition
   if len(widths)==6:r=np.r_[r,1-b@np.linalg.solve(A+gamma*L,np.ones(n))]
   return r
  for k in range(3):
   x=np.r_[rng.normal(0,.4,m),rng.normal(0,.7,m),rng.normal(0,.2,n)]
   if k==0 and widths in [[1,2,2,2,1],[1,2,2,2,2,1]]:
    q=json.loads((old/('D5F_r01.json' if len(widths)==5 else 'D6L_r04.json')).read_text());x=np.r_[np.array(q['alpha'],float)[ix],np.array(q['Gamma'],float)[ix]/float(q['gamma']),np.array(q['b'],float)]
   t=time.monotonic()
   try:
    r=least_squares(fun,x,jac='cs',max_nfev=160,ftol=1e-12,gtol=1e-12,xtol=1e-12,bounds=(-100,100))
    A,L,b=unpack(r.x);v=vm(A,L);rank=int(np.linalg.matrix_rank(v[low],tol=1e-9))
    row=dict(widths=widths,start=k,n=n,unknowns=len(x),equations=len(r.fun),nfev=r.nfev,status=int(r.status),max_res=float(max(abs(r.fun))),l2_res=float(np.linalg.norm(r.fun)),order4_weight_rank=rank,embedded_nullity=n-rank,max_coef=float(max(abs(r.x))),b_l1=float(sum(abs(b))),seconds=time.monotonic()-t,alpha=A.tolist(),L=L.tolist(),b=b.tolist(),gamma=gamma)
   except Exception as e:row=dict(widths=widths,start=k,error=repr(e))
   f.write(json.dumps(row,allow_nan=False)+'\n');f.flush();print({k:v for k,v in row.items() if k not in ['alpha','L','b']},flush=True)
