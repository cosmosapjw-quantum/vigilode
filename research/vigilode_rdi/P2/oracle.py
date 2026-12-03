"""Independent exact rational block algebra for the actual native displacement map."""
from pathlib import Path
import json,sys
import sympy as sp
import numpy as np
p=Path(__file__).resolve().parent
Q=lambda v:sp.Rational(float(v))
def m(v):return sp.Matrix([[Q(x) for x in row] for row in v])
def vec(v):return sp.Matrix([Q(x) for x in v])
def num(v):return np.array(v,dtype=float).reshape(-1)
def l2(v):return float(np.linalg.norm(num(v)))
def rec(data):
 n=2;S=5
 L,A=m(data["L"]),m(data["A"]);h=Q(data["h"]);tab=data["tableau"];gamma=Q(tab["gamma"])
 ai,ae=m(tab["ai"]),m(tab["ae"]);D=sp.eye(n)-h*gamma*L
 I=sp.eye(n);T=sp.zeros(S*n);M=sp.eye(S*n)
 for i in range(S):
  T[i*n:(i+1)*n,i*n:(i+1)*n]=D
  for j in range(i):
   T[i*n:(i+1)*n,j*n:(j+1)*n]=-h*(ai[i+1,j+1]*L+ae[i+1,j+1]*A)
   M[i*n:(i+1)*n,j*n:(j+1)*n]=ai[i+1,j+1]/gamma*I
 assert T.det()!=0
 # A separate exact recurrence reconstructs the discrete method on exact arithmetic
 # with forcing values emitted from the native model (binary64 stage-time rounding).
 y=vec(data["y"]);F=[vec(x) for x in data["forcing_at_stage"]]
 exactI=[h*L*y];exactE=[h*(A*y+F[0])]
 for i in range(1,6):
  rhs=gamma*exactI[0]+sum((ai[i,j]*exactI[j]+ae[i,j]*exactE[j] for j in range(i)),sp.zeros(n,1))
  u=D.inv()*rhs
  exactI.append(h*L*(y+u));exactE.append(h*(A*(y+u)+F[i]))
 weights={"main":vec(tab["b"]),"embedded":vec(tab["low"]),"defect":vec(tab["b"])-vec(tab["low"])}
 for theta in [0.25,0.5,0.75,1.]:
  s=Q(theta);weights[f"dense_{theta}"]=s*vec(tab["d1"])+s**2*vec(tab["d2"])+s**3*vec(tab["d3"])
 exact_readouts={k:(sp.zeros(n,1) if k=="defect" else y)+sum((w[i]*(exactI[i]+exactE[i]) for i in range(6)),sp.zeros(n,1)) for k,w in weights.items()}
 records=[]
 for run in data["runs"]:
  r=sp.zeros(10,1);max_r_diff=0.;norms=[];actualI=[h*L*y];actualE=[h*(A*y+F[0])]
  for i,row in enumerate(run["stages"]):
   rhs,u=vec(row["rhs"]),vec(row["u"])
   residual=rhs-D*u
   r[i*n:(i+1)*n,0]=residual
   max_r_diff=max(max_r_diff,l2(residual-vec(row["r"])))
   norms.append(l2(residual))
   actualI.append(h*L*y+(u-rhs)/gamma)
   actualE.append(h*(A*(y+u)+F[i+1]))
  delta=T.inv()*M*r
  omega=data["budget"]["omega"];upper=sum(w*x for w,x in zip(omega,norms))
  assert max_r_diff<2e-13
  readouts={}
  for k,w in weights.items():
   B=sp.Matrix.hstack(*[w[i+1]*h*(L+A) for i in range(S)])
   C=sp.Matrix.hstack(*[w[i+1]/gamma*I for i in range(S)])
   out=B*delta+C*r
   ell=sp.Matrix([1,-2]);z=T.T.inv()*B.T*ell
   assert (ell.T*out)[0]==(z.T*M*r+ell.T*C*r)[0]
   reconstructed=(sp.zeros(n,1) if k=="defect" else y)+sum((w[i]*(actualI[i]+actualE[i]) for i in range(6)),sp.zeros(n,1))
   exact_minus_native=exact_readouts[k]-reconstructed
   disagreement=l2(exact_minus_native-out)
   assert disagreement<=2e-12
   assert l2(out)<=upper*(1+1e-10)+1e-28
   if k=="main":obs=vec(run["high"])
   elif k.startswith("dense_"):obs=vec(run["dense"][[0.25,0.5,0.75,1.].index(float(k[6:]))])
   else:obs=None
   native_error=None if obs is None else l2(exact_readouts[k]-obs-out)
   if native_error is not None:assert native_error<=2e-12
   readouts[k]={"predicted_norm":l2(out),"exact_minus_reconstructed":l2(exact_minus_native),"oracle_disagreement":disagreement,"native_disagreement":native_error,"goal_dual_exact":True}
  # native WRMS is on signed defect; reconstructed stages include raw recovery
  defv=sum((weights["defect"][i]*(actualI[i]+actualE[i]) for i in range(6)),sp.zeros(n,1))
  wrms=float(np.linalg.norm(num(defv)/(1e-8+1e-6*np.maximum(abs(num(y)),abs(np.asarray(run["high"])))))/np.sqrt(n))
  assert abs(wrms-run["wrms"])<2e-7
  records.append({"amplitude":run["amplitude"],"residual_norms":norms,"max_residual_trace_disagreement":max_r_diff,"output_majorant":upper,"readouts":readouts,"native_wrms":run["wrms"],"reconstructed_wrms":wrms})
 return {"case":data["case"],"matrix_dim":10,"kappa":data["budget"]["kappa"],"records":records}
rows=[rec(json.loads((p/f"DIAG_{c}.json").read_text())) for c in ["affine2","nonnormal2"]]
# Exact counterexamples: a zero signed goal can hide a nonzero state error;
# nonnormal shifted inverse has amplification not controlled by eigenvalues.
v=sp.Matrix([0,1]);ell=sp.Matrix([1,0]);assert ell.dot(v)==0 and v.dot(v)==1
N=sp.Matrix([[-1,100],[0,-1]]);R=(sp.eye(2)-N).inv()
assert R==sp.Matrix([[sp.Rational(1,2),25],[0,sp.Rational(1,2)]])
out={"status":"PASS_FINITE_ASSERTIONS","cases":rows,"goal_zero_counterexample":True,"nonnormal_resolvent_exact":str(R),"residual_sign":"exact-minus-inexact; direct recovery feedthrough C*r","scope":"rational reconstruction with floating-point forcing and native trace; not a roundoff enclosure or nonlinear bound"}
(p/"ORACLE.json").write_text(json.dumps(out,indent=2)+"\n")
print(json.dumps(out,indent=2))
