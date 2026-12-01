"""Independent face assembly and three integrations, bounded by parent process."""
import sys,json,math,time
from pathlib import Path
import numpy as np, scipy
from scipy.sparse import coo_matrix,diags
from scipy.integrate import solve_ivp
s=json.loads(Path(sys.argv[1]).read_text());shape=s['shape'];n=math.prod(shape);K=s['K'];law=s['law'];ids=np.arange(n)
strides=np.cumprod([1]+shape[:-1]);coords=[(ids//stride)%m for stride,m in zip(strides,shape)]
a=np.where(sum(x>=m//2 for x,m in zip(coords,shape))%2==0,2/(K+1),2*K/(K+1))
q=s['q_scale']*np.where(coords[0]<shape[0]//2,1.125,1.875)
ii=[];jj=[];gg=[];wall=np.zeros(n)
for x,m,stride in zip(coords,shape,strides):
 rate=s['D']*(m+1)**2;i=ids[x+1<m];j=i+stride
 ii.append(i);jj.append(j);gg.append(rate*(a[i]+a[j])/2)
 wall+=rate*a*((x==0).astype(float)+(x==m-1))
i=np.concatenate(ii);j=np.concatenate(jj);g=np.concatenate(gg)
A=coo_matrix((np.concatenate([-g,g,g,-g,-wall-.5]),(np.concatenate([i,i,j,j,ids]),np.concatenate([i,j,i,j,ids]))),shape=(n,n)).tocsc()
A.sum_duplicates();A.sort_indices()
assert A.nnz==s['nnz'] and (A-A.T).nnz==0 and np.min(g)>0
def rhs(t,u):return A@u+q*u*(1-u)
def jac(t,u):return A+diags(q*(1-2*u),format='csc')
def rel(a,b,scale):return float(np.max(np.abs(a-b))/max(1.,float(np.max(scale))))
errs=[]
for z in s['probes']:
 y=np.array(z['y']);r=q*y*(1-y)
 errs.append(rel(rhs(0.,y),np.array(z['rhs']),abs(A)@abs(y)+abs(r)))
 J=jac(0.,y)
 for v,out in zip(s['directions'],z['jvps']):
  v=np.array(v);errs.append(rel(J@v,np.array(out),abs(J)@abs(v)))
assert max(errs)<1e-13
# Diffusion stiffness PSD follows by exact face incidence form; no need to
# compute cancellation-sensitive near-zero row sums for an admission gate.
y0=np.array(s['y0']);runs=[];ends=[]
for meth,tol in [('DOP853',1e-11),('DOP853',1e-12),('Radau',1e-11)]:
 t=time.monotonic();opt={'jac':jac}if meth=='Radau'else{}
 sol=solve_ivp(rhs,(0.,s['T']),y0,method=meth,rtol=tol,atol=.001*tol,t_eval=[s['T']],**opt)
 assert sol.success and sol.t.tolist()==[s['T']] and np.all(np.isfinite(sol.y))
 ends.append(sol.y[:,-1]);runs.append({'method':meth,'rtol':tol,'seconds':time.monotonic()-t,'nfev':sol.nfev,'njev':sol.njev,'nlu':sol.nlu})
r=ends[1];sc=.001+np.abs(r);proxy=max(float(np.max(np.abs(x-r)/sc))for x in ends)
print(json.dumps({'shape':shape,'K':K,'law':law,'D':s['D'],'T':s['T'],'q_scale':s['q_scale'],'n':n,'nnz':A.nnz,'native_action_backward_scaled':errs,'runs':runs,'proxy':proxy,'endpoints':[x.tolist()for x in ends],'scipy':scipy.__version__,'numpy':np.__version__,'q_minmax':[float(q.min()),float(q.max())],'scope':'independent numerical reference disagreement, not certified global bound'}),flush=True)
