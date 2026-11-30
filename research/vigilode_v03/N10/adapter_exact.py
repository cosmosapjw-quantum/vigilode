#!/usr/bin/env python3
from fractions import Fraction as Q
from pathlib import Path
import sympy as S
import json,sys
checks=[]
def ck(name,x):
 assert bool(x),name
 checks.append(name)
def enc(x):
 if isinstance(x,Q):return str(x)
 if isinstance(x,dict):return {k:enc(v) for k,v in x.items()}
 if isinstance(x,list):return [enc(v) for v in x]
 return x
y,h,l,a,b,x,t=S.symbols('y h l a b x t', positive=True)
z=S.symbols('z',positive=True)
chi1=(y/(1-h*l))**2-y*y/(1-2*h*l)
chi2=(y+h)**2-(y*y+2*h*y/(1-h/y))
ck('decay_symbolic',S.factor(chi1+y*y*h*h*l*l/((1-h*l)**2*(1-2*h*l)))==0)
ck('translation_symbolic',S.factor(chi2+h*h*(y+h)/(y-h))==0)
ck('decay_order',S.limit(chi1/h**2,h,0)==-l*l*y*y)
ck('translation_order',S.limit(chi2/h**2,h,0)==-1)
ck('decay_chain_rule',S.diff(2*l*z,z)==l+l)
ck('translation_curvature',S.diff(2*S.sqrt(z),z).subs(z,y*y)==1/y)
ck('flow_decay_descent',S.simplify((y*S.exp(l*h))**2-y*y*S.exp(2*l*h))==0)
ck('flow_translation_descent',S.diff((y+t)**2,t)==2*(y+t))
ck('endpoint_derivative',S.diff(b*(t+x/a),x)==b/a)
ck('saltation',S.simplify(1+(b-a)/a-b/a)==0)
ck('equal_rate', (b/a).subs(b,a)==1)
rows=[]
for model,hs in [('Decay',[Q(1),Q(1,2),Q(1,4),Q(1,8)]),('Translation',[Q(1,4),Q(1,8),Q(1,16),Q(1,32)])]:
 for h0 in hs:
  if model=='Decay':
   sy=1/(1+h0);tz=1/(1+2*h0);sim=Q(-1);cur=Q(-1)
   closed=-h0*h0/((1+h0)**2*(1+2*h0))
  else:
   sy=1+h0;tz=1+2*h0/(1-h0);sim=Q(0);cur=Q(1)
   closed=-h0*h0*(1+h0)/(1-h0)
  d=sy*sy-tz;ck('coordinate_defect',d==closed and d<0)
  ck('curvature_not_optional',cur!=0 and sim+cur!=sim)
  rows.append({'model':model,'h':h0,'source':sy,'target':tz,'q_source':sy*sy,'defect':d,'scaled_defect':d/h0**2,'similarity':sim,'curvature':cur,'jacobian':sim+cur})
ck('first_decay',rows[0]['defect']==Q(-1,12))
ck('first_translation',rows[4]['defect']==Q(-5,48))
event=[]
for a0,b0 in [(Q(1),Q(2)),(Q(1,2),Q(2)),(Q(1,4),Q(2)),(Q(1,8),Q(2)),(Q(1),Q(1))]:
 x0=-3*a0/8;delta=a0/16;T=Q(1);tau=-x0/a0;shift=-(x0+delta)/a0
 xi=b0/a0;endpoint=b0*(T+x0/a0);pert=b0*(T+(x0+delta)/a0)
 ck('event_isolated',0<tau<1 and 0<shift<1)
 ck('event_timing',shift-tau==-delta/a0)
 ck('endpoint_affine',pert-endpoint==xi*delta)
 ck('dual_pairing',3*(pert-endpoint)==3*xi*delta)
 event.append({'a':a0,'b':b0,'x0':x0,'delta':delta,'time':tau,'perturbed_time':shift,'endpoint':endpoint,'perturbed_endpoint':pert,'xi':xi,'dual_minus':3*xi,'difference':pert-endpoint,'remainder':Q(0)})
ck('grazing_sensitivity_diverges',S.limit(b/a,a,0,dir='+')==S.oo)
# Missing curvature gives wrong translation numerical defect (+h^2 vs actual negative).
mutant=(Q(1)+Q(1,4))**2-(Q(1)+2*Q(1,4));ck('curvature_mutation',mutant==Q(1,16) and mutant!=rows[4]['defect'])
out={'status':'PASS_EXACT','assertions':len(checks),'checks':checks,'coordinate':rows,'event':event,'scope':'exact symbolic identities and finite rational parameter cases; no generic event detector or nonlinear adaptive covariance'}
Path(sys.argv[1]).write_text(json.dumps(enc(out),indent=2)+'\n')
print('EXACT',len(checks),'coordinate',len(rows),'event',len(event))
