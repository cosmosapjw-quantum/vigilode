from pathlib import Path
import json,mpmath as m,numpy as np
p=Path(__file__).resolve().parent;root=p.parents[2]
m.mp.dps=80
j=json.loads((root/'research/vigilode_rdi/H1/COEFFICIENTS.json').read_text())
tab=next(g for g in j['graphs'] if g['method']=='ARK43')
q=lambda x:m.mpf(float(x))
M=lambda a:m.matrix([[q(x) for x in row] for row in a])
A=M([[-1.,.4],[.7,-2.]])
AE=M(tab['explicit']);AI=M(tab['implicit']);b=m.matrix(list(map(q,tab['b'])))
dense=[m.matrix(list(map(q,j['ark43_native'][f'dense_d{i}']))) for i in (1,2,3)]
gamma=q(j['ark43_native']['gamma'])
ref=json.loads((p/'REFERENCES.json').read_text())['cases']
def norm(x):return float(m.norm(x))
def g(t):return m.matrix([1+q(.2)*m.sin(3*t),q(.7)+q(.1)*m.cos(2*t)])
def gp(t):return m.matrix([q(.6)*m.cos(3*t),-q(.2)*m.sin(2*t)])
def branch(t,y,h,L,nc):
 I=m.eye(2);Y=[];v=[]
 for i in range(6):
  rhs=y.copy()
  for k in range(i):
   rhs+=h*(AI[i,k]*L*Y[k]+AE[i,k]*(F(t+q(tab['c'][k])*h,Y[k],L,nc)))
  yi=m.lu_solve(I-h*AI[i,i]*L,rhs)
  Y.append(yi);v.append(h*(L*yi+F(t+q(tab['c'][i])*h,yi,L,nc)))
 end=y.copy()
 for k in range(6):end+=b[k]*v[k]
 def d(th):
  th=m.mpf(th);r=y.copy();endpoly=y.copy()
  for k in range(6):
   r+=(th*dense[0][k]+th**2*dense[1][k]+th**3*dense[2][k])*v[k]
   endpoly+=(dense[0][k]+dense[1][k]+dense[2][k])*v[k]
  return r+th*(end-endpoly)
 return end,d
def F(t,y,L,nc):
 if nc:return A*y
 gt=g(t);e=y-gt
 return gp(t)-L*gt+A*e+m.matrix([q(.1)*e[0]**2,-q(.08)*e[1]**2])
# H1 native graph abscissa key validated explicitly by lookup, no assumed inference.
out=[]
for name in ['NC2','NL2','PR2']:
 tr=json.loads((p/f'DIAG_{name}.json').read_text());L=M(ref[name]['L']);h=q(tr['h']);y=m.matrix(list(map(q,tr['y0'])));nc=name=='NC2'
 c,dc=branch(0,y,h,L,nc);mid,d1=branch(0,y,h/2,L,nc);f,d2=branch(h/2,mid,h/2,L,nc);r=(16*f-c)/15
 errors={k:norm(m.matrix(list(map(q,tr[k])))-v) for k,v in [('coarse',c),('fine',f),('rich',r)]}
 for i,th in enumerate([0,.25,.5,.75,1]):
  fi=d1(2*th) if th<=.5 else d2(2*th-1)
  v=(16*fi-dc(th))/15;errors[f'dense_{th}']=norm(m.matrix(list(map(q,tr['dense'][i])))-v)
 assert max(errors.values())<3e-12,(name,errors)
 ratios=[]
 for row in tr['rows']:
  b0=m.matrix(list(map(q,row['rhs'])));u=m.matrix(list(map(q,row['solution'])));res=b0-(m.eye(2)-q(row['shift'])*L)*u
  ratios.append(norm(res)/row['tol'])
 assert len(ratios)==15 and max(ratios)<1
 assert tr['work']['rhs_calls']==17 and tr['work']['linear_solves']==15 and tr['graph']['residual_checks']==15
 out.append({'case':name,'max_oracle_disagreement':max(errors.values()),'readouts':errors,'independent_residual_ratios':ratios,'max_residual_over_tol':max(ratios)})
(p/'ORACLE.json').write_text(json.dumps({'status':'PASS_FINITE_ASSERTIONS','cases':out,'precision_digits':80,'readout_count':24,'stage_residual_count':45,'scope':'independent monolithic state-form stage recurrence using native dyadic coefficients, exact represented inputs; ordinary f64 callbacks differ by rounding'},indent=2)+'\n')
print('ORACLE',out)
