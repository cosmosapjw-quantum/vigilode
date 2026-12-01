"""Independent unchanged FV face assembly, actual native IC and areas, no new stencil."""
import sys,json,math,time,hashlib
from pathlib import Path
import numpy as np
import scipy
from scipy.sparse import coo_matrix,diags
from scipy.integrate import solve_ivp
src=Path(sys.argv[1]);other=Path(sys.argv[2]);method=sys.argv[3];tol=float(sys.argv[4])
a=json.loads(src.read_text());b=json.loads(other.read_text())
assert a==b,"RC2/current represented IC, area or callback probe mismatch"
nt,np0=a['nt'],a['np'];assert (nt,np0) in [(64,128),(96,192)]
n=nt*np0;ix=np.arange(n);row=ix//np0;col=ix%np0
dt=math.pi/nt;dp=math.tau/np0;y=np.array(a['y0']);area=np.array(a['area'])
theta=(row+.5)*dt;phi=col*dp
area2=2*np.sin(theta)*math.sin(dt/2)*dp
area_rel=float(np.max(np.abs(area2/area-1)))
assert area_rel<3e-14 and abs(area.sum()-4*math.pi)<1e-12
coef=1+.8*np.sin(2*phi+1)*np.sin(theta)+.15*np.cos(3*theta)
east=row*np0+(col+1)%np0
south_i=ix[row+1<nt];south_j=south_i+np0
eg=.5*(coef+coef[east])*dt/(np.sin(theta)*dp)
sg=.5*(coef[south_i]+coef[south_j])*np.sin((row[south_i]+1)*dt)*dp/dt
i=np.concatenate([ix,south_i]);j=np.concatenate([east,south_j]);g=np.concatenate([eg,sg])
assert np.min(g)>0
A=coo_matrix((np.concatenate([-g/area[i],g/area[i],g/area[j],-g/area[j]]),(np.concatenate([i,i,j,j]),np.concatenate([i,j,i,j]))),shape=(n,n)).tocsc()
A.sum_duplicates();A.sort_indices()
def rhs(t,u):return A@u+1.5*u*(1-u)
def jac(t,u):return A+diags(1.5*(1-2*u),format='csc')
def rel(x,z):return float(np.max(np.abs(x-z))/max(1.,float(np.max(np.abs(x)))))
rhs_err=rel(rhs(0,y),np.array(a['rhs']))
j0=jac(0,y);jvp_err=[rel(j0@np.array(v),np.array(r))for v,r in zip(a['directions'],a['jvps'])]
K=diags(area)@A;skew=K-K.T
skew_err=float(np.max(np.abs(skew.data))) if skew.nnz else 0.
mass_err=float(np.max(np.abs(area@A)));null_err=float(np.max(np.abs(A@np.ones(n))))
assert rhs_err<5e-10 and max(jvp_err)<5e-12 and skew_err<1e-11 and mass_err<1e-10 and null_err<1e-7
t=time.monotonic();s=solve_ivp(rhs,(0,.2),y,method=method,rtol=tol,atol=.001*tol,jac=jac,t_eval=[.2]);elapsed=time.monotonic()-t
assert s.success and len(s.t)==1 and s.t[0]==.2
print(json.dumps({'nt':nt,'np':np0,'n':n,'method':method,'rtol':tol,'atol':.001*tol,'t':s.t.tolist(),'endpoint':s.y[:,-1].tolist(),'nfev':s.nfev,'njev':s.njev,'nlu':s.nlu,'wall_s':elapsed,'scipy':scipy.__version__,'numpy':np.__version__,'source_sha256':hashlib.sha256(src.read_bytes()).hexdigest(),'other_source_sha256':hashlib.sha256(other.read_bytes()).hexdigest(),'actual_source_parity':True,'area_rel':area_rel,'rhs_rel':rhs_err,'jvp_rel':jvp_err,'diffusion_nnz':A.nnz,'weighted_skew_max':skew_err,'conservation_max':mass_err,'null_max':null_err,'coefficient_minmax':[float(coef.min()),float(coef.max())],'scope':'independently assembled semidiscrete FV; empirical reference, not rigorous bound'}),flush=True)
