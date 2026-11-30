#!/usr/bin/env python3
"""Independent Fraction oracle over actual emitted interval and stored point records."""
from fractions import Fraction as F
from pathlib import Path
import json,sys,hashlib,math
N=Path(__file__).resolve().parent
checks=[]
def ck(n,v):
 assert bool(v),n
 checks.append(n)
def q(x):return F.from_float(float(x))
def iv(x):return tuple(q(v) for v in x)
def covers(v,a,b=None):
 lo,hi=iv(v);return lo<=a and hi>=(a if b is None else b)
def expneg(x):
 assert 0<=x<=1
 t=s=F(1)
 for i in range(1,42):
  t*=x/i;s+=(-1)**i*t
  if i==40:hi=s
 return s,hi
def bracket(v):
 x=float(v);d=q(x)
 return [math.nextafter(x,-math.inf) if d>v else x,math.nextafter(x,math.inf) if d<v else x]
log=Path(sys.argv[1]);exact=N/'EXACT_RESULTS.json';ref=json.loads(exact.read_text())
raw=log.read_text().splitlines()
coords=[json.loads(l.split('N10_COORD ',1)[1]) for l in raw if 'N10_COORD ' in l]
events=[json.loads(l.split('N10_EVENT ',1)[1]) for l in raw if 'N10_EVENT ' in l]
ck('coordinate_count',len(coords)==8)
ck('event_count',len(events)==5)
co=[];ev=[]
for r in coords:
 h=q(r['h']);y=q(r['y']);mode=r['model']
 e=next(x for x in ref['coordinate'] if x['model']==mode and F(x['h'])==h)
 for k in ['source','target','q_source','defect','similarity','curvature','jacobian']:
  ck('exact_'+k,covers(r[k],F(e[k])))
 src=F(e['source']);target=F(e['target']);chi=F(e['defect'])
 if mode=='Decay':
  lo,hi=expneg(h);ds=1+h;dt=1+2*h
 else:
  lo=hi=1+h;ds=1;dt=1-h
 ck('source_shift',covers(r['source_denominator'],ds))
 ck('target_shift',covers(r['target_denominator'],dt))
 ck('true_flow_source',covers(r['flow_source'],lo,hi))
 ck('true_flow_readout',covers(r['flow_readout'],lo*lo,hi*hi))
 ck('source_flow_defect',covers(r['source_flow_defect'],src-hi,src-lo))
 ck('target_flow_defect',covers(r['target_flow_defect'],target-hi*hi,target-lo*lo))
 ck('readout_lipschitz',q(r['readout_lipschitz_upper'])>=2*max(src,hi))
 ck('connection_majorant',q(r['connection_majorant'])>=abs(chi))
 ck('source_target_space',r['source_id']==1 and r['target_id']==2 and r['epoch']==7)
 sy=q(r['stored_source']);tz=q(r['stored_target']);sd=q(r['stored_defect'])
 computed_readout=sy*sy-tz
 ck('stored_vector_defect',covers(r['stored_vector_readout_defect'],computed_readout))
 ck('readout_rounding',covers(r['evaluation_defect'],computed_readout-sd))
 ck('method_vs_actual',covers(r['reference_step_discrepancy'],chi-computed_readout))
 ck('negative',iv(r['defect'])[1]<0)
 co.append({'model':mode,'h':float(h),'exact_defect':str(chi),'exact_interval_binary64':bracket(chi),'defect_interval':r['defect'],'scaled_defect':float(chi/h**2),'majorant':r['connection_majorant'],'stored_defect':r['stored_defect'],'stored_vector_readout_defect':r['stored_vector_readout_defect'],'work':r['work']})
for r in events:
 a=q(r['a']);b=q(r['b']);d=r['derivative'];f=r['finite'];e=next(x for x in ref['event'] if F(x['a'])==a and F(x['b'])==b)
 x=F(e['x0']);delta=F(e['delta']);xi=b/a
 ck('derivative_only_serialization',d['status']=='DerivativeOnly' and not d['finite_error_certificate'] and 'remainder' not in d)
 ck('finite_proof_serialization',f['status']=='ExactAffineSameEventNeighborhood' and f['finite_error_certificate'] and f['remainder']==[0.,0.] and bool(f['remainder_proof']))
 for record in [d,f]:
  c=record['crossing'];lo,hi=iv(c['neighborhood'])
  ck('same_event_bound',0<-hi/a<=-lo/a<q(c['terminal_time']) and a>=q(c['margin'])>0 and b>0)
  ck('single_event',c['event_count']==1 and c['stamp']==[1,2,0,0,7])
  ck('event_time_box',covers(c['event_time'],-hi/a,-lo/a))
  ck('both_initials',lo<=x<=hi and lo<=x+delta<=hi)
 ck('denominator',covers(d['denominator'],a))
 ck('reset',covers(d['reset_jacobian'],F(1)))
 ck('saltation',covers(d['saltation'],xi))
 ck('event_time_sensitivity',covers(d['time_sensitivity'],-1/a))
 ck('dual',covers(d['dual_minus'],3*xi))
 ck('base',covers(f['base'],F(e['endpoint'])))
 ck('perturbed',covers(f['perturbed'],F(e['perturbed_endpoint'])))
 ck('time_diff',covers(f['time_difference'],F(e['perturbed_time'])-F(e['time'])))
 ck('actual_endpoint_difference',covers(f['endpoint_difference'],F(e['difference'])))
 ck('linear_transport',covers(f['linear_transport'],xi*delta))
 ck('goal_pairing',covers(f['goal_difference'],3*xi*delta))
 ck('zero_remainder',covers(f['remainder'],F(e['remainder'])))
 ev.append({'a':float(a),'b':float(b),'exact_xi':str(xi),'derivative':d,'finite':f})
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
out={'status':'PASS_EXACT_RUNTIME','assertions':len(checks),'checks':checks,'coordinate':co,'events':ev,'inputs':{str(p):sha(p) for p in [log,exact,Path(__file__)]},'scope':'Actual emitted finite scalar prototype cases, independent exact rational formula and 40/41 term alternating exp brackets; no production solver, generalized reset engine or timing claim'}
Path(sys.argv[2]).write_text(json.dumps(out,indent=2)+'\n')
print('RUNTIME_ORACLE',len(checks),'coordinate',len(co),'event',len(ev))
for r in co:print(r['model'],r['h'],r['exact_defect'],r['defect_interval'],r['scaled_defect'],r['majorant'])
for r in ev:print('EVENT',r['a'],r['b'],r['exact_xi'],r['derivative']['time_sensitivity'],r['finite']['endpoint_difference'])
