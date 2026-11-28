from pathlib import Path
import json,time,numpy as np,mpmath as mp
from scipy.optimize import least_squares
from construct import T,IX,black,density,size,CHAIN
P=Path(__file__).resolve().parent
rows=[json.loads(l) for l in (P/'COMPACT_SEARCH.jsonl').read_text().splitlines()]
q=min(rows,key=lambda x:x.get('max_res',1e99));assert q['widths']==[1,2,2,2,2,1]
n=q['n'];lev=np.repeat(np.arange(6),q['widths']);ix=np.where(lev[:,None]>lev[None,:]);m=len(ix[0])
g=q['gamma'];target=np.array([0 if black(t) else 1/density(t) for t in T])
def unpack(x):
 A=np.zeros((n,n),dtype=x.dtype);L=np.eye(n,dtype=x.dtype);A[ix]=x[:m];L[ix]=x[m:2*m];return A,L,x[2*m:]
def values(A,L):
 v=[]
 for t in T:
  if t[0]:w=L@v[IX[t[1][0]]]
  else:
   w=np.ones(n,dtype=A.dtype)
   for c in t[1]:w*=A@v[IX[c]]
  v.append(w)
 return np.array(v)
def fun(x):
 A,L,b=unpack(x);return np.r_[values(A,L)@b-target,1-b@np.linalg.solve(A+g*L,np.ones(n))]
x=np.r_[np.array(q['alpha'])[ix],np.array(q['L'])[ix],np.array(q['b'])]
r=least_squares(fun,x,jac='cs',max_nfev=480,ftol=1e-14,gtol=1e-14,xtol=1e-14,bounds=(-100,100))
A,L,b=unpack(r.x);V=values(A,L);print('REFINE64',max(abs(r.fun)),r.nfev,'jac sv',np.linalg.svd(r.jac,compute_uv=False)[-12:],flush=True)
mp.mp.dps=70
# Exact scalar depth6 gamma is the previous V16 root, solve algebraic equation at high precision.
gm=mp.findroot(lambda x:720*x**6-4320*x**5+5400*x**4-2400*x**3+450*x*x-36*x+1,(mp.mpf('.33'),mp.mpf('.34')))
X=[mp.mpf(float(v)) for v in r.x]
def unpack_mp(x):
 A=mp.zeros(n);L=mp.eye(n)
 for k,(i,j) in enumerate(zip(*ix)):A[int(i),int(j)]=x[k];L[int(i),int(j)]=x[m+k]
 return A,L,mp.matrix(x[2*m:])
def mvals(A,L):
 v=[]
 for t in T:
  if t[0]:w=L*v[IX[t[1][0]]]
  else:
   w=mp.matrix([1]*n)
   for c in t[1]:
    z=A*v[IX[c]];w=mp.matrix([a*b for a,b in zip(w,z)])
  v.append(w)
 return v
def mf(x):
 A,L,b=unpack_mp(x);V=mvals(A,L)
 return mp.matrix([(b.T*w)[0]-(0 if black(t) else mp.mpf(1)/density(t)) for t,w in zip(T,V)]+[1-(b.T*mp.lu_solve(A+gm*L,mp.matrix([1]*n)))[0]])
# Projected corrections on the fixed f64 Jacobian, preserve monotone residual.
jac=np.linalg.pinv(r.jac,rcond=1e-11);pin=mp.matrix(jac.tolist());hist=[]
for i in range(21):
 f=mf(X);err=max(abs(v) for v in f);hist.append(mp.nstr(err,40));print('MP',i,hist[-1],flush=True)
 if i==20 or err<mp.mpf('1e-45'):break
 delta=pin*f;best=None
 for k in range(8):
  trial=[a-b*mp.mpf(2)**(-k) for a,b in zip(X,delta)];er=max(abs(v) for v in mf(trial))
  if er<err:best=trial;break
 if best is None:break
 X=best
A,L,b=unpack_mp(X);vf=values(np.array(A.tolist(),float),np.array(L.tolist(),float));low=vf[[size(t)<=4 for t in T]]
u,s,v=np.linalg.svd(low,full_matrices=True);null=v[-1]
dr=float(np.max(abs(low@null)));df=float(vf[IX[CHAIN]]@null)
out={'status':'NUMERICAL_CANDIDATE_NOT_EXACT_CERTIFIED','widths':q['widths'],'seed_start':q['start'],'initial_residual':q['max_res'],'f64_refined_residual':float(max(abs(r.fun))),'nfev':r.nfev,'mp_residual_history':hist,'gamma':mp.nstr(gm,65),'alpha':[[mp.nstr(A[i,j],65) for j in range(n)] for i in range(n)],'L':[[mp.nstr(L[i,j],65) for j in range(n)] for i in range(n)],'b':[mp.nstr(v,65) for v in b],'order4_singular_values':s.tolist(),'approx_null_residual':dr,'approx_chain5_response':df,'approx_null_vector':null.tolist()}
(P/'COMPACT_REFINED.json').write_text(json.dumps(out,indent=2)+'\n');print('COMPACT',hist[-1],dr,df)
