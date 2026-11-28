import json,sys,pathlib,time
import numpy as np,scipy
from scipy import sparse,linalg
from scipy.sparse.linalg import expm_multiply
from scipy.integrate import solve_ivp
P=pathlib.Path(__file__).resolve().parent
TOLS=[1e-3,1e-4,1e-5,1e-6,1e-7,1e-8,1e-9]
def specification():
    return [
        dict(id='box2',cells=[24,20],lengths=[1.,1.4],D=[.2,.07],bc=['P','P'],tf=.12),
        dict(id='box3',cells=[10,8,6],lengths=[1.,1.4,.7],D=[.2,.07,.3],bc=['P']*3,tf=.12),
        dict(id='sphere',cells=[12,24],radius=1.3,D=[.15],tf=.12),
        dict(id='mixed',cells=[12,8,4],lengths=[1.,1.4,.7],D=[.2,.07,.3],bc=['P','N','D'],tf=.12),
        dict(id='allen',cells=[16,12],lengths=[1.,1.4],D=[.08,.08],bc=['P','N'],tf=.25),
    ]
def matrix(c):
    n=int(np.prod(c['cells'])); i=[];j=[];v=[]
    def add(a,b,z):i.append(a);j.append(b);v.append(z)
    if c['id']=='sphere':
        nt,np_=c['cells'];R=c['radius'];D=c['D'][0]
        dt=np.pi/nt; dp=2*np.pi/np_
        faces=dt*np.arange(nt+1)
        area=R**2*dp*(np.cos(faces[:-1])-np.cos(faces[1:]))
        theta=(np.arange(nt)+.5)*dt
        for r in range(nt):
            for k in range(np_):
                a=r*np_+k
                z=D*dt/(np.sin(theta[r])*dp*area[r])
                for b in [r*np_+(k-1)%np_,r*np_+(k+1)%np_]:add(a,b,z);add(a,a,-z)
                for f,b in [(r,a-np_),(r+1,a+np_)]:
                    if 0<f<nt:
                        z=D*np.sin(faces[f])*dp/(dt*area[r]);add(a,b,z);add(a,a,-z)
        weights=np.repeat(area,np_)
    else:
        cells=c['cells']; dims=len(cells)
        stride=np.cumprod([1]+cells[:-1]); h=np.array(c['lengths'])/cells
        for a in range(n):
            coord=[(a//int(s))%m for s,m in zip(stride,cells)]
            for ax,(m,k,z,bc) in enumerate(zip(cells,coord,np.array(c['D'])/h**2,c['bc'])):
                for sign in [-1,1]:
                    b=k+sign
                    if 0<=b<m:add(a,a+sign*int(stride[ax]),z);add(a,a,-z)
                    elif bc=='P':add(a,a+((b%m)-k)*int(stride[ax]),z);add(a,a,-z)
                    elif bc=='D':add(a,a,-2*z)
        weights=np.full(n,np.prod(h))
    A=sparse.coo_matrix((v,(i,j)),shape=(n,n)).tocsr()
    return A,weights
def err(y,r):
    return float(np.max(np.abs(y-r)/(1+np.abs(r))))
def functions(c,A):
    if c['id']=='allen':
        return lambda t,y:A@y+y-y**3, lambda t,y:A+sparse.diags(1-3*y*y)
    return lambda t,y:A@y, A
def refs():
    rows=[]
    for c in specification():
        A,w=matrix(c); n=len(w);k=np.arange(n,dtype=float)
        y=.5+.2*np.sin(.137*k)+.15*np.cos(1.73*k)+.04*np.sin(2.71*k)
        direction=np.cos(.317*k)-.2*np.sin(1.83*k)
        f,j=functions(c,A); tf=c['tf']; span=(0.,tf)
        if c['id']=='allen':
            a=solve_ivp(f,span,y,method='Radau',jac=j,rtol=2.5e-13,atol=1e-15,t_eval=[tf])
            b=solve_ivp(f,span,y,method='DOP853',rtol=2.5e-13,atol=1e-15,t_eval=[tf])
            assert a.success and b.success
            ref=a.y[:,-1]; other=b.y[:,-1]
            methods=['Radau','DOP853']
        else:
            ref=expm_multiply(tf*A,y)
            root=np.sqrt(w); S=(root[:,None]*A.toarray())/root[None,:]
            assert np.max(np.abs(S-S.T))<1e-10
            lam,V=linalg.eigh((S+S.T)/2,check_finite=True)
            other=(V@(np.exp(tf*lam)*(V.T@(root*y))))/root
            methods=['expm_multiply','weighted_eigh']
        u=err(other,ref)
        assert u<=1e-11,(c['id'],u)
        J=j(0.,y) if callable(j) else j
        row={**c,'n':n,'y0':y.tolist(),'direction':direction.tolist(),'rhs0':f(0.,y).tolist(),'jvp0':(J@direction).tolist(),'weights':w.tolist(),'reference':ref.tolist(),'reference_uncertainty_proxy':u,'reference_methods':methods,'conservative':c['id'] in ['box2','box3','sphere']}
        rows.append(row);print(c['id'],n,u,flush=True)
    (P/'REFERENCES.json').write_text(json.dumps({'numpy':np.__version__,'scipy':scipy.__version__,'cases':rows},allow_nan=False,separators=(',',':'))+'\n')
def external():
    rows=json.loads((P/'REFERENCES.json').read_text())['cases']
    for c in rows:
        A,_=matrix(c);f,j=functions(c,A);y=np.array(c['y0']);ref=np.array(c['reference']);tf=c['tf']
        for tol in TOLS:
            for rep in range(3):
                t=time.perf_counter_ns()
                sol=solve_ivp(f,(0.,tf),y,method='Radau',jac=j,rtol=tol,atol=tol*1e-3,first_step=.02,t_eval=None)
                ns=time.perf_counter_ns()-t
                print('VR1_EXT '+json.dumps({'case':c['id'],'rtol':tol,'rep':rep,'success':bool(sol.success),'final_time':float(sol.t[-1]),'error':err(sol.y[:,-1],ref) if sol.success else None,'elapsed_ns':ns,'accepted_steps':len(sol.t)-1,'nfev':sol.nfev,'njev':sol.njev,'nlu':sol.nlu,'timing_authority':'diagnostic_only'},allow_nan=False),flush=True)
if __name__=='__main__':
    {'ref':refs,'external':external}[sys.argv[1]]()
