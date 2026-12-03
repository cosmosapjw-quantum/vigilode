"""Independent finite-dimensional RHS and analytic sparse Jacobians for RDI V1.
No candidate imports. Native fixture initial values are consumed when available.
All variables/coefficient values dimensionless; periodic grids, identity mass.
"""
from pathlib import Path
from types import SimpleNamespace
from typing import Any, Callable, Dict, Tuple
import ast, hashlib, json, math
import numpy as np
import scipy
from scipy import sparse
from scipy.linalg import expm

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
FRACTIONS = np.array([0,.037,.119,.207,.331,.419,.557,.683,.771,.863,.947,1.])
HIST_IDS = [f"IMEX-{i}" for i in range(1,7)] + [f"ADV-{i}" for i in range(1,5)]

def diag(x): return sparse.diags(x, format="csc")
def shift(n): return sparse.diags(np.ones(n-1), 1, shape=(n,n), format="csc")
def initial(n):
    return np.array([1+.2*math.sin(.17*(i+1))+.1*math.cos(.31*(i+1)) for i in range(n)])

def periodic_operator(shape, diffusivity, variable=False):
    n = math.prod(shape); rows=[]; cols=[]; vals=[]
    for idx in np.ndindex(shape):
        row = np.ravel_multi_index(idx, shape)
        dsum=0.
        for axis,N in enumerate(shape):
            for direction in [-1,1]:
                neighbor=list(idx);neighbor[axis]=(neighbor[axis]+direction)%N
                col=np.ravel_multi_index(tuple(neighbor),shape)
                if variable:
                    face=np.array([idx[a]/shape[a] for a in range(len(shape))])
                    face[axis]+=direction*.5/N
                    coeff=.02*(1+.7*math.sin(2*math.pi*face[0])*math.cos(2*math.pi*face[1]))
                else: coeff=diffusivity
                val=coeff*N*N
                rows.append(row);cols.append(col);vals.append(val);dsum+=val
        rows.append(row);cols.append(row);vals.append(-dsum)
    return sparse.coo_matrix((vals,(rows,cols)),shape=(n,n)).tocsc()

def last_advection(shape, speed):
    n=math.prod(shape);rows=[];cols=[];vals=[];N=shape[-1]
    for idx in np.ndindex(shape):
        r=np.ravel_multi_index(idx,shape)
        for sgn in [-1,1]:
            j=list(idx);j[-1]=(j[-1]+sgn)%N
            rows.append(r);cols.append(np.ravel_multi_index(tuple(j),shape))
            vals.append(-speed*sgn*N*.5)
    return sparse.coo_matrix((vals,(rows,cols)),shape=(n,n)).tocsc()

def _fixture(cid):
    p=HERE/"fixtures"/(cid+".json")
    return json.loads(p.read_text()) if p.exists() else None

def native_initial(cid, fallback):
    d=_fixture(cid)
    return np.array(d["y0"],dtype=float) if d is not None else np.array(fallback,dtype=float)

def new_model(cid, nsteps=None, use_native_initial=True):
    if cid in ("H05EXACT","H05HL"): base="H05"
    else: base=cid
    ns={"H01":32,"H02":64,"H03":64,"H04":64,"H05":32,"H06":32,"H07":192,"H08":1008,"H09":768,"H10":48}
    Ts={"H01":2.,"H02":.5,"H03":.4,"H04":1.,"H05":.5,"H06":1.,"H07":.3,"H08":.2,"H09":.2,"H10":.5}
    n=ns[base];T=Ts[base];i=np.arange(n);S=shift(n);L=sparse.csc_matrix((n,n));A=None;exact=None
    y0=initial(n); q=1+.3*np.sin(.19*i)
    g=lambda t: 1+.2*np.sin(3*t+.11*i)
    gp=lambda t: .6*np.cos(3*t+.11*i)
    if base=="H01":
        F=lambda t,y: -.4*y+.2*np.sin(t+.1*i)-.05*y**3
        JF=lambda t,y: diag(-.4-.15*y*y)
    elif base=="H02":
        L=diag(-10.**(4*i/(n-1)));A=-.2*sparse.eye(n,format="csc")
        F=lambda t,y:A@y
        JF=lambda t,y:A
    elif base=="H03":
        L=diag(-(20+180*i/(n-1)));A=70*S
        F=lambda t,y:A@y
        JF=lambda t,y:A
    elif base=="H04":
        L=diag(-(1+.05*i));rr=[];cc=[];vv=[]
        for j in range(n//2):
            rr += [2*j,2*j+1];cc += [2*j+1,2*j];vv += [-(15+2*j),15+2*j]
        A=sparse.coo_matrix((vv,(rr,cc)),shape=(n,n)).tocsc()
        F=lambda t,y:A@y
        JF=lambda t,y:A
    elif base in ("H05","H06"):
        omega=3 if base=="H05" else 4
        g=lambda t:1+.2*np.sin(omega*t+.11*i)
        gp=lambda t:.2*omega*np.cos(omega*t+.11*i)
        if base=="H05":
            L=diag(-(10+100000*i/(n-1)))+20*S
            if cid=="H05HL":
                assert nsteps is not None
                L=L*(nsteps/512.)
            Lat=lambda t:L
        else:
            L=diag(-(1+9*i/(n-1)))
            Lat=lambda t:L*(1+99*np.sin(np.pi*t)**2)
        F=lambda t,y:gp(t)-Lat(t)@g(t)-q*(y**3-g(t)**3)
        JF=lambda t,y:diag(-3*q*y*y)
        y0=g(0) + (0 if cid in ("H05EXACT","H05HL") else .015*np.cos(.23*i))
    elif base=="H07":
        L=periodic_operator((n,),.04)
        F=lambda t,y:2*y*(1-y)
        JF=lambda t,y:diag(2*(1-2*y))
        y0=.6+.15*np.sin(2*np.pi*i/n)+.1*np.cos(6*np.pi*i/n)
    elif base=="H08":
        shape=(28,36);L=periodic_operator(shape,.025);A=last_advection(shape,.3)
        F=lambda t,y:A@y+1.2*y*(1-y)
        JF=lambda t,y:A+diag(1.2*(1-2*y))
        x,z=np.indices(shape);y0=(.6+.15*np.sin(2*np.pi*x/shape[0])+.1*np.cos(4*np.pi*z/shape[1])).ravel()
    elif base=="H09":
        shape=(24,32);L=periodic_operator(shape,.02,True)
        F=lambda t,y:.8*y*(1-y)
        JF=lambda t,y:diag(.8*(1-2*y))
        x,z=np.indices(shape);y0=(.6+.1*np.sin(2*np.pi*x/shape[0])+.12*np.cos(2*np.pi*z/shape[1])).ravel()
    elif base=="H10":
        r=40*(1+i/n)
        F=lambda t,y:.1*np.cos(t+.1*i)+.3*(S@y)
        JF=lambda t,y:.3*S
        y0=.2*np.sin(.2*i)
    if use_native_initial and cid not in ("H05EXACT","H05HL"):
        y0=native_initial(cid,y0)
    if base=="H06":
        G=lambda t,y:Lat(t)@y
        JG=lambda t,y:Lat(t)
        rhs=lambda t,y:gp(t)+Lat(t)@(y-g(t))-q*(y**3-g(t)**3)
    elif base=="H10":
        G=lambda t,y:-r*(y-y**3/3)
        JG=lambda t,y:diag(-r*(1-y*y))
        rhs=lambda t,y:F(t,y)+G(t,y)
    else:
        G=lambda t,y:L@y
        JG=lambda t,y:L
        if base=="H05":
            rhs=lambda t,y:gp(t)+L@(y-g(t))-q*(y**3-g(t)**3)
        else: rhs=lambda t,y:F(t,y)+G(t,y)
    jac=lambda t,y:JF(t,y)+JG(t,y)
    if base in ("H02","H03","H04"):
        mat=(L+A).toarray()
        exact=lambda ts:np.array([expm(mat*t)@y0 for t in ts])
    if cid in ("H05EXACT","H05HL"): exact=lambda ts:np.array([g(t) for t in ts])
    return SimpleNamespace(case=cid,n=n,T=T,times=FRACTIONS*T,y0=y0,L=L,A=A,F=F,G=G,JF=JF,JG=JG,rhs=rhs,jac=jac,exact=exact,source="independent V1 equations",supported=base not in ("H06","H10"))

def historical_model(cid):
    f=_fixture(cid)
    if f is None: raise FileNotFoundError(HERE/"fixtures"/(cid+".json"))
    data=f.get("L_csc",f)
    cp=data.get("col_ptr",data.get("csc_col_ptr"))
    ri=data.get("row_idx",data.get("csc_row_idx"))
    vv=data.get("values",data.get("csc_values"))
    n=int(f["n"]);T=float(f.get("T",f.get("tf")))
    L=sparse.csc_matrix((vv,ri,cp),shape=(n,n))
    ext=np.array(f.get("extra_f64",[]))
    src=ROOT/"tools/benchmarks/imex_adversarial/python_diffrax_imex_bench.py"
    tree=ast.parse(src.read_text())
    node=next(x for x in tree.body if isinstance(x,ast.FunctionDef) and x.name=="make_numpy_nonlinear_and_jac")
    env={"np":np,"scipy":scipy,"math":math,"Tuple":Tuple,"Callable":Callable,"CaseFixture":Any}
    exec(compile(ast.Module(body=[node],type_ignores=[]),str(src),"exec"),env)
    cf=SimpleNamespace(case_id=cid,n=n,extra_f64=ext)
    F,JF=env["make_numpy_nonlinear_and_jac"](cf)
    G=lambda t,y:L@y
    rhs=lambda t,y:G(t,y)+F(t,y)
    jac=lambda t,y:L+JF(t,y)
    return SimpleNamespace(case=cid,n=n,T=T,times=FRACTIONS*T,y0=np.array(f["y0"]),L=L,A=None,F=F,G=G,JF=JF,JG=lambda t,y:L,rhs=rhs,jac=jac,exact=None,source="historical frozen Python analytic RHS+native declared L; crosscheck native diagnostic",supported=n<=8192)

def model(cid, **kw):
    return historical_model(cid) if cid in HIST_IDS else new_model(cid,**kw)

def rel(a,b):
    a=np.asarray(a);b=np.asarray(b)
    return float(np.max(np.linalg.norm(a-b,axis=-1)/np.maximum(np.linalg.norm(b,axis=-1),1e-30)))

def checksum(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
