import numpy as np, scipy.linalg as la, scipy.sparse.linalg as sl, json,sys
from pathlib import Path
cases=[]
for n in [48,144,288]:
 for r in [1,3]:
  for typ in ['diffusive','skew']:
   m=2; k=np.arange(n,dtype=float);A=np.zeros((n,3))
   A[:,1]=-82. if typ=='diffusive' else -2.
   A[1:,0]=40. if typ=='diffusive' else -40.
   A[:-1,2]=40.
   U=np.array([.1*np.cos((j+1)*.11*(k+1)) for j in range(r)]).T.copy()
   V=np.array([-.15*np.sin((j+1)*.07*(k+1))/n for j in range(r)]).T.copy()
   B=np.stack([.2*np.cos(.13*k),.12*np.sin(.19*k)],axis=1)
   C=-B.T/n;D=np.array([[-1.5,.25],[-.25,-.8]])
   J=np.block([[np.diag(A[:,1])+np.diag(A[1:,0],-1)+np.diag(A[:-1,2],1)+U@V.T,B],[C,D]])
   y=np.r_[.3*np.cos(.17*k)+.11*np.sin(.63*k),.2,-.1];tf=.25
   x=la.expm(tf*J)@y;z=sl.expm_multiply(tf*J,y)
   proxy=float(np.max(abs(x-z)/(1+abs(x)))+64*np.finfo(float).eps*max(1,np.max(abs(x))))
   assert proxy<1e-10
   cases.append(dict(id=f'{typ}-{n}-r{r}',n=n,m=m,r=r,a=A.ravel().tolist(),b=B.ravel().tolist(),c=C.ravel().tolist(),d=D.ravel().tolist(),u=U.ravel().tolist(),v=V.ravel().tolist(),dense=J.ravel().tolist(),y0=y.tolist(),reference=x.tolist(),tf=tf,reference_uncertainty_proxy=proxy))
Path(sys.argv[1]).write_text(json.dumps(dict(cases=cases),separators=(',',':'))+'\n')
print(len(cases),'cases','max proxy',max(c['reference_uncertainty_proxy'] for c in cases))
