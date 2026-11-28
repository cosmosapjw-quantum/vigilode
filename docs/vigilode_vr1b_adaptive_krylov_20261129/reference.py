from pathlib import Path
import json,sys,math,time
import numpy as np, scipy
from scipy.linalg import expm
from scipy.integrate import solve_ivp
P=Path(__file__).resolve().parent
OLD=P.parent/'vigilode_vr1a_matched_error_20261129'/'REFERENCES.json'
def make():
    old=json.loads(OLD.read_text())
    rows=old['cases']
    for id in ['stiff','osc','nonnormal']:
        n=96; k=np.arange(n,dtype=float)
        y=.5+.2*np.sin(.137*k)+.15*np.cos(1.73*k)
        direction=np.cos(.317*k)-.2*np.sin(1.83*k)
        if id=='stiff':
            rates=-np.geomspace(.1,1e4,n); A=np.diag(rates); tf=.15
            analytic=lambda t:np.exp(t*rates)*y
            params={'rates':rates.tolist()}
        elif id=='osc':
            damp=np.linspace(.5,5,n//2);freq=np.linspace(1,120,n//2);A=np.zeros((n,n))
            for j,(a,w) in enumerate(zip(damp,freq)):A[2*j:2*j+2,2*j:2*j+2]=[[-a,-w],[w,-a]]
            tf=.5
            def analytic(t):
                z=(y[::2]+1j*y[1::2])*np.exp((-damp+1j*freq)*t)
                r=np.empty(n);r[::2]=z.real;r[1::2]=z.imag;return r
            params={'damp':damp.tolist(),'freq':freq.tolist()}
        else:
            a,b=3.,30.;A=-a*np.eye(n)+b*np.eye(n,k=1);tf=.25
            y=np.zeros(n);y[-1]=1.
            def analytic(t):
                v=np.zeros(n);v[-1]=1.
                for k in range(1,n):v[-1-k]=v[-k]*b*t/k
                return math.exp(-a*t)*v
            params={'decay':a,'coupling':b}
        r=analytic(tf); other=expm(tf*A)@y
        u=float(np.max(abs(r-other)/(1+abs(r))))
        assert u<=1e-10,(id,u)
        gain=max(np.linalg.norm(analytic(t))/np.linalg.norm(y) for t in np.linspace(0,tf,101))
        rows.append(dict(id=id,n=n,tf=tf,y0=y.tolist(),direction=direction.tolist(),rhs0=(A@y).tolist(),jvp0=(A@direction).tolist(),reference=r.tolist(),reference_uncertainty_proxy=u,reference_methods=['closed_form','scipy_dense_expm'],conservative=False,matrix=A.tolist(),sampled_state_l2_gain=float(gain),**params))
        print(id,n,u,gain,flush=True)
    (P/'REFERENCES.json').write_text(json.dumps({'numpy':np.__version__,'scipy':scipy.__version__,'cases':rows},allow_nan=False,separators=(',',':'))+'\n')
def external():
    for c in json.loads((P/'REFERENCES.json').read_text())['cases']:
        if 'matrix' not in c:continue
        A=np.array(c['matrix']); y=np.array(c['y0']);ref=np.array(c['reference']);tf=c['tf']
        for tol in [1e-3,1e-5,1e-7,1e-9]:
            for rep in range(3):
                s=time.perf_counter_ns();sol=solve_ivp(lambda t,y:A@y,(0.,tf),y,method='Radau',jac=A,rtol=tol,atol=tol*1e-3,first_step=.02,t_eval=[tf]);ns=time.perf_counter_ns()-s
                e=float(np.max(abs(sol.y[:,-1]-ref)/(1+abs(ref)))) if sol.success else None
                print('VR1B_EXT '+json.dumps(dict(case=c['id'],rtol=tol,rep=rep,success=bool(sol.success),error=e,elapsed_ns=ns,nfev=sol.nfev,njev=sol.njev,nlu=sol.nlu,final_time=float(sol.t[-1]) if len(sol.t) else None),allow_nan=False),flush=True)
if __name__=='__main__':{'ref':make,'external':external}[sys.argv[1]]()
