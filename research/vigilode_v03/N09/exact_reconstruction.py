#!/usr/bin/env python3
"""Exact handoff identities and independent rational Bernstein/analytic checks."""
from fractions import Fraction as Q
from pathlib import Path
from math import comb, factorial
import json,sys,hashlib
N=Path(__file__).resolve().parent
checks=[]
def ck(n,x):
 assert x,n
 checks.append(n)
def q(x):return Q.from_float(float(x))
def pair(x):return tuple(q(v) for v in x)
def cover(x,l,h=None):
 a,b=pair(x);return a<=l and b>=(l if h is None else h)
def padd(a,b):
 r=[Q(0)]*max(len(a),len(b))
 for i,v in enumerate(a):r[i]+=v
 for i,v in enumerate(b):r[i]+=v
 return r
def pscale(a,b):return [v*b for v in a]
def pmul(a,b):
 r=[Q(0)]*(len(a)+len(b)-1)
 for i,x in enumerate(a):
  for j,y in enumerate(b):r[i+j]+=x*y
 return r
def pdiff(a):return [(i+1)*x for i,x in enumerate(a[1:])] or [Q(0)]
def pintegral(a):return sum(x/(i+1) for i,x in enumerate(a))
def bern(a,l,h):
 n=len(a)-1
 t=[sum(a[j]*comb(j,k)*l**(j-k)*(h-l)**k for j in range(k,n+1)) for k in range(n+1)]
 b=[sum(t[k]*Q(comb(i,k),comb(n,k)) for k in range(i+1)) for i in range(n+1)]
 return min(b),max(b)
def exp_neg(x):
 assert 0<=x<=1
 t=Q(1);s=t
 for i in range(1,42):
  t*=x/i;s+=(-1)**i*t
  if i==40:upper=s
 return s,upper
def exp_bounds(x):
 if x<=0:return exp_neg(-x)
 l,h=exp_neg(x);return 1/h,1/l
def exact_polynomial_exp_negative(k,n):
 return [(-k)**j/Q(factorial(j)) for j in range(n+1)]
def encode(v):
 if isinstance(v,Q):return str(v)
 if isinstance(v,list):return [encode(x) for x in v]
 if isinstance(v,dict):return {k:encode(x) for k,x in v.items()}
 return v
# y'=y^2, U=1, psi=1. r=1, J=2, s=-2,
# (e^2+2e)=(1-t)^-2-1, integral = 1/3-1/4.
T=Q(1,4);err=T/(1-T);center=T;correction=1/(1-T)-1-T
ck('nonlinear_exact',err==Q(1,3) and center==Q(1,4) and correction==Q(1,12) and err==center+correction)
ck('jump_sign',Q(0)-Q(1,8)==-Q(1,8))
ck('moving_mu',Q(1)-Q(1,2)==Q(1,2))
ck('metric_jump',Q(2)**2==4)
ck('nonlinear_omission',center!=err)
if len(sys.argv)==2:
 out={'assertions':len(checks),'checks':checks,'nonlinear':{'goal':err,'center':center,'correction':correction},'jump':'-1/8','moving_metric':{'mu':'1/2','factor':2,'terminal_euclidean':'exp(-1/8)/8','terminal_weighted':'exp(1/8)/4'},'scope':'exact analytic fixture identities only'}
 Path(sys.argv[1]).write_text(json.dumps(encode(out),indent=2)+'\n')
 print('EXACT',len(checks));sys.exit(0)
tab=N.parent/'N03/ACTUAL_TABLEAU.json';dense=json.loads(tab.read_text())['dense_d']
log=Path(sys.argv[1]);cases=[json.loads(l.split('N09_CASE ',1)[1]) for l in log.read_text().splitlines() if 'N09_CASE ' in l]
ck('runtime_case_count',len(cases)==7)
out=[]
for v in cases:
 id=v['id'];g=v['numbers'];slabs=g['slabs'];depth=v['depth'];cap=Q(1,100) if id=='native' else Q(3,4)
 # Native candidate cap is represented 0.01, not exact 1/100.
 cap=q(.01) if id=='native' else cap
 m={'nonlinear':([[0,0],[0,0]],1),'jump':([[0,0],[0,0]],0),'moving':([[-Q(1,2),0],[0,-Q(1,2)]],0),'nonnormal':([[-1,2],[0,-1]],0),'native':([[-2,0],[0,-2]],0)}
 A,c=m[id];qs=[];rs=[];ss=[]
 init={'nonlinear':[Q(1),Q(0)],'jump':[Q(0),Q(0)],'moving':[Q(1,8),Q(0)],'nonnormal':[Q(0),Q(1,8)],'native':[Q(1),Q(0)]}[id]
 ell,kgoal={'nonlinear':([1,0],0),'jump':([1,0],0),'moving':([1,0],0),'nonnormal':([1,1],1),'native':([2,0],1)}[id]
 initial_pair= sum(q(x)*(y-q(z)) for x,y,z in zip(slabs[0]['dual_start'],init,slabs[0]['start']))
 ck('initial_pair',cover(g['initial'],initial_pair))
 res_pair=Q(0);jump_pair=Q(0)
 for i,s in enumerate(slabs):
  h=q(s['h']);t0=q(s['t0']);t1=q(s['t1'])
  ck('exact_time',t1-t0==h)
  if id=='native':
   a=v['records'][i];d=[]
   for row in dense:
    val=0.
    for co,st in zip(row,a['stages']):val+=float(co)*float(st)
    d.append(q(val))
   y0=q(a['y0']);y1=q(a['y1'])
   u=[[y0,y1-y0+d[0],d[1]-d[0],d[2]-d[1],-d[2]],[Q(0)]*5]
  else:
   u=[[q(s['start'][j])]+[Q(0)]*4 for j in range(2)]
  for j in range(2):
   ck('exact_endpoints',u[j][0]==q(s['start'][j]) and sum(u[j])==q(s['end'][j]))
   for k,x in enumerate(u[j]):ck('power_coeff',cover(s['power'][j][k],x))
  r=[padd(padd(pscale(u[0],A[j][0]),pscale(u[1],A[j][1])),pscale(pdiff(u[j]),-1/h)) for j in range(2)]
  if c:r[0]=padd(r[0],pscale(pmul(u[0],u[0]),c))
  r=[a+[Q(0)]*(9-len(a)) for a in r]
  for j in range(2):
   for k,x in enumerate(r[j]):ck('residual_coeff',cover(s['residual_power'][j][k],x))
  psi=[[q(a),q(b)-q(a)] for a,b in zip(s['dual_start'],s['dual_end'])]
  P=h*sum(pintegral(pmul(psi[j],r[j])) for j in range(2))
  ck('exact_pairing',cover(s['signed_integral'],P));res_pair+=P
  J=[[padd([Q(A[0][0])],pscale(u[0],2*c)),[Q(A[0][1])]],[ [Q(A[1][0])],[Q(A[1][1])]]]
  sd=[pscale(padd(padd(pscale(pdiff(psi[j]),1/h),pmul(J[0][j],psi[0])),pmul(J[1][j],psi[1])),-1) for j in range(2)]
  qs.append(u);rs.append(r);ss.append(sd)
  if i:
   jump=[q(a)-q(b) for a,b in zip(slabs[i-1]['end'],s['start'])]
   receipt=g['jumps'][i-1]
   for j in range(2):ck('jump_value',cover(receipt['jump'][j],jump[j]))
   jp=sum(x*q(y) for x,y in zip(jump,s['dual_start']));jump_pair+=jp
   ck('jump_pairing',cover(receipt['pairing'],jp))
   if id=='moving':ck('moving_factor',q(receipt['factor'])==2 and receipt['observer_factor']>=2)
 ck('all_residual_pairing',cover(g['residual_pairing'],res_pair))
 ck('all_jump_pairing',cover(g['jump_pairing'],jump_pair))
 ck('cell_count',len(g['cells'])==len(slabs)*(1<<depth))
 for cell in g['cells']:
  i=cell['slab'];s=slabs[i];l,h=pair(cell['theta']);t0=q(s['t0']);dt=q(s['h']);a=t0+dt*l;b=t0+dt*h
  ck('time_cell',cover(cell['time'],a,b))
  for j in range(2):
   ck('whole_curve_bernstein',cover(cell['curve'][j],*bern(qs[i][j],l,h)))
   ck('whole_residual_bernstein',cover(cell['residual'][j],*bern(rs[i][j],l,h)))
   ck('whole_dual_bernstein',cover(cell['dual_residual'][j],*bern(ss[i][j],l,h)))
  rate=q(s['rate']);scale=q(s['scale'])
  wl,wh=exp_bounds(rate*a)[0]*scale,exp_bounds(rate*b)[1]*scale
  ck('weight_entire_cell',cover(cell['weight'],wl,wh))
  ck('metric_entire_cell',cover(cell['H'][0][0],wl**2,wh**2))
  ck('metric_dot_entire_cell',cover(cell['Hdot'][0][0],2*rate*wl**2,2*rate*wh**2))
  ck('strict_tube',q(cell['whole_radius'])<cap and q(cell['after'])<cap)
  # Exact analytic full-cell error bound; no point sampling used.
  if id=='nonlinear':
   ue=b/(1-b)
   ck('analytic_entire_tube',ue<=q(cell['euclidean_radius']))
  elif id=='jump':
   err=abs(q(s['start'][0]))
   ck('analytic_entire_tube',err<=q(cell['euclidean_radius']))
  elif id=='moving':
   upper=scale*exp_bounds(b/2)[1]/8
   ck('analytic_weighted_entire_tube',upper<=q(cell['whole_radius']))
   ck('moving_mu',q(cell['mu'])>=Q(1,2))
  elif id=='nonnormal':
   # ||exp(A t)e0||^2=e^-2t (1+4t^2)/64; nonincreasing.
   upper=exp_bounds(-2*a)[1]*(1+4*a*a)/64
   ck('analytic_entire_tube',upper<=q(cell['euclidean_radius'])**2)
  else:
   # e^-2t0 times local alternating polynomial (positive), minus exact stored quartic.
   bl,bh=exp_bounds(-2*t0)
   lo=padd(pscale(exact_polynomial_exp_negative(2*dt,19),bl),pscale(qs[i][0],-1))
   hi=padd(pscale(exact_polynomial_exp_negative(2*dt,18),bh),pscale(qs[i][0],-1))
   eb=(bern(lo,l,h)[0],bern(hi,l,h)[1])
   ck('analytic_entire_tube',max(abs(x) for x in eb)<=q(cell['euclidean_radius']))
  # Check actual mean-Jacobian leaf includes the derivative over the
  # independently preselected candidate tube (not merely the true error).
  if c:
   radius=cap/q(cell['weight'][0]);u_lo,u_hi=pair(cell['curve'][0])
   ck('tube_jacobian',cover(cell['jacobian_tube'][0][0],2*(u_lo-radius),2*(u_hi+radius)))
  else:
   for j in range(2):
    for k in range(2):ck('constant_J',cover(cell['jacobian_tube'][j][k],Q(A[j][k])))
 # Analytic terminal goal interval, exact rational or exp brackets.
 if id=='nonlinear':yl=yh=Q(4,3);zl=zh=Q(0)
 elif id=='jump':yl=yh=zl=zh=Q(0)
 elif id=='moving':yl,yh=[x/8 for x in exp_bounds(-Q(1,8))];zl=zh=Q(0)
 elif id=='nonnormal':
  lo,hi=exp_bounds(-Q(1,4));yl,yh=lo/16,hi/16;zl,zh=lo/8,hi/8
 else:yl,yh=exp_bounds(-Q(1));zl=zh=Q(0)
 g0=ell[0]*yl+ell[1]*zl+kgoal*yl**2;g1=ell[0]*yh+ell[1]*zh+kgoal*yh**2
 saved=[q(x) for x in slabs[-1]['end']];ideal=ell[0]*saved[0]+ell[1]*saved[1]+kgoal*saved[0]**2;stored=q(g['computed_goal'])
 ck('terminal_eval',cover(g['terminal_evaluation'],ideal-stored))
 ck('global_ideal',cover(g['ideal_interval'],g0-ideal,g1-ideal))
 ck('global_evaluated',cover(g['interval'],g0-stored,g1-stored))
 ck('global_forward',max(abs(g0-stored),abs(g1-stored))<=q(g['forward_goal_bound']))
 out.append({'id':id,'depth':depth,'actual_goal_bracket':[float(g0-stored),float(g1-stored)],'center':g['center'],'radius':g['radius'],'interval':g['interval'],'forward_bound':g['forward_goal_bound'],'terminal_euclidean_radius':g['terminal_euclidean_radius'],'terminal_weighted_radius':g['terminal_weighted_radius'],'max_residual':max(max(abs(a) for a in c['residual'][0]) for c in g['cells']),'max_whole_radius':max(c['whole_radius'] for c in g['cells']),'work':g['work']})
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
result={'status':'PASS_EXACT_RUNTIME','assertions':len(checks),'checks':checks,'cases':out,'inputs':{str(p):sha(p) for p in [tab,log,Path(__file__)]},'scope':'Exact rational Bernstein ranges over entire normalized cells and independent exact rational exponential Taylor brackets of analytic solutions; finite fixtures only. No sample-based certificate.'}
Path(sys.argv[2]).write_text(json.dumps(result,indent=2)+'\n')
print('RUNTIME_ORACLE',len(checks),'cases',len(out))
for x in out: print(x['id'],x['depth'],x['actual_goal_bracket'],x['interval'],x['radius'],x['terminal_euclidean_radius'],x['max_residual'])
