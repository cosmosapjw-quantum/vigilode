"""Frozen ratio bank, real forward Radau start; fixed/alternating grid diagnostics."""
from pathlib import Path
import json,math,time
import numpy as np
from scipy.integrate import solve_ivp
from scipy.linalg import lu_factor,lu_solve
P=Path(__file__).resolve().parent
tables=json.loads((P/'EXACT_TABLES.json').read_text());cases=json.loads((P/'REFERENCES.json').read_text())['cases']
rows=[]
def model(c):
 if c['id']=='osc':
  n=c['n'];J=np.zeros((n,n))
  for i,(a,w) in enumerate(zip(c['damp'],c['freq'])):J[2*i:2*i+2,2*i:2*i+2]=[[-a,-w],[w,-a]]
  return lambda t,y:J@y,lambda t,y:J
 l=c['lambda']
 def f(t,y):
  x,v,s=y;return np.array([l*(x-np.cos(s))-np.sin(s)+v*v,(x-1)*v,1.])
 def j(t,y):
  x,v,s=y;return np.array([[l,2*v,l*np.sin(s)-np.cos(s)],[v,x-1.,0.],[0.,0.,0.]])
 return f,j
for c in cases:
 if c['id'] not in ['osc','coupled','stiff_coupled']:continue
 f,j=model(c);y0=np.array(c['y0']);ref=np.array(c['reference']);tf=c['tf'];n=len(y0)
 for name,tab in tables.items():
  cs=np.array([float(__import__('fractions').Fraction(v))for v in tab['nodes']]);g=tab['gamma_f64'];bank={b['ratio']:{k:np.array(v)for k,v in b['f64'].items()}for b in tab['banks']}
  for N in [16,32,64,128]:
   for kind in ['uniform','alternating']:
    h0=tf/(N if kind=='uniform' else 2+(N-2)*1.125);ts=(1+cs)*h0
    a=solve_ivp(f,(0,2*h0),y0,method='Radau',jac=j,t_eval=ts,rtol=2.5e-13,atol=1e-15)
    ok=a.success and a.y.shape[1]==6;t=2*h0;completed=0;peak=0.;max_raw=0.;stop=None
    try:
     if not ok:raise ArithmeticError('starter incomplete')
     Y=a.y.T.copy();F=np.array([f(ti,y)for ti,y in zip(ts,Y)]);h=h0
     for k in range(N-2):
      ratio='1' if kind=='uniform' else '5/4' if k%2==0 else '4/5'
      h*=float(__import__('fractions').Fraction(ratio));b=bank[ratio];anchor=Y[-1].copy();delta=Y-anchor
      W=np.eye(n)-h*g*j(t,anchor);lu=lu_factor(W,check_finite=False)
      rhs=b['H']@delta+h*b['A']@F;u=lu_solve(lu,rhs.T,check_finite=False).T
      Y=anchor+b['Theta']@delta+u
      if not np.isfinite(Y).all() or np.max(abs(Y))>1e100:raise ArithmeticError('nonfinite or magnitude cap')
      max_raw=max(max_raw,float(np.max(abs(rhs-u@W.T)/(1+abs(rhs)))))
      peak=max(peak,float(np.max(abs(Y))));F=np.array([f(t+ci*h,y)for ci,y in zip(cs,Y)]);t+=h;completed+=1
     ok=completed==N-2 and abs(t-tf)<=64*np.finfo(float).eps*max(1,tf)
    except Exception as e:ok=False;stop=str(e)
    row={'case':c['id'],'table':name,'N':N,'grid':kind,'success':bool(ok),'completed':completed,'final_time':t,'error':float(np.max(abs(Y[-1]-ref)/(1+abs(ref))))if ok else None,'max_raw_residual':max_raw,'peak_state':peak,'starter_rhs':a.nfev,'starter_jac':a.njev,'starter_lu':a.nlu,'stop':stop}
    rows.append(row);print(row,flush=True)
(P/'DENSE_VARIABLE.json').write_text(json.dumps({'rows':rows,'scope':'actual Radau start, exact J dense research, fixed ratio bank only'},indent=2,allow_nan=False)+'\n')
