import json,pathlib,statistics as st,collections,math
P=pathlib.Path(__file__).resolve().parent
refs={x['id']:x for x in json.loads((P/'REFERENCES.json').read_text())['cases']}
arms=['S','P1','Exp1','Exp4','PeerD1','PeerM1','PeerM4'];tols=[1e-3,1e-5,1e-7,1e-9]
def read(name,tag):
 p=P/name
 return [json.loads(l.split(tag+' ',1)[1]) for l in p.read_text().splitlines() if l.startswith(tag+' ')] if p.exists() else []
runs=read('native.log','VR3A_RUN');alloc=read('native.log','VR3A_ALLOC');thread=read('native.log','VR3A_THREAD');sources=read('native.log','VR3A_SOURCE');fixed=read('fixed.log','VR3A_FIXED')
g=collections.defaultdict(list)
for r in runs:g[r['case'],r['arm'],r['rtol']].append(r)
pts={}
for c in refs:
 for a in arms:
  for t in tols:
   rs=g[c,a,t];complete=len(rs)==3 and {x['rep'] for x in rs}=={0,1,2}
   ok=complete and all(x['result']['success'] for x in rs)
   parity=complete and all(x['parity_to_first'] is True for x in rs if x['rep']!=0)
   p=dict(case=c,arm=a,rtol=t,repeats=len(rs),successful=ok,parity=parity)
   if rs:
    p.update(result=rs[0]['result'],median_ns=st.median(x['elapsed_ns'] for x in rs),all_runs=[x['result'] for x in rs])
    if ok:p['error_plus_proxy']=max(x['result']['error'] for x in rs)+refs[c]['reference_uncertainty_proxy']
   pts[c,a,t]=p
matches=[]
for c in refs:
 for e in [1e-5,1e-7,1e-9]:
  m=dict(case=c,ceiling=e,selected={})
  for a in arms:
   pool=[p for p in pts.values() if p['case']==c and p['arm']==a and p['successful'] and p['parity'] and p['error_plus_proxy']<=e]
   m['selected'][a]=min(pool,key=lambda p:p['median_ns']) if pool else None
  matches.append(m)
summary={}
for a in arms:
 p=[x for x in pts.values() if x['arm']==a];ok=[x for x in p if x['successful']]
 m=[(x['selected'][a],x['selected']['P1'],x['selected']['S']) for x in matches if x['selected'][a] and x['selected']['P1'] and x['selected']['S']]
 summary[a]=dict(groups=len(p),complete_groups=sum(x['repeats']==3 for x in p),success_groups=len(ok),repeat_parity_groups=sum(x['parity'] for x in p),covered=sum(x['selected'][a] is not None for x in matches),compared_to_both=len(m),median_vs_p1=st.median(b['median_ns']/x['median_ns'] for x,b,_ in m) if m else None,median_vs_s=st.median(b['median_ns']/x['median_ns'] for x,_,b in m) if m else None,median_steps_vs_p1=st.median(x['result']['accepted']/b['result']['accepted'] for x,b,_ in m) if m else None,total_success_jvp=sum(x['result']['work']['jvp_calls'] for x in ok),total_success_rhs=sum(x['result']['work']['rhs_calls'] for x in ok),total_success_jac=sum(x['result']['work']['jacobian_builds'] for x in ok),total_success_newton=sum(x['result']['work']['nonlinear_iterations'] for x in ok))
 if a.startswith('Peer'):
  summary[a].update(backend_checks=sum(x['result']['detail'].get('backend_residual_checks',0) for x in ok),backend_violations=sum(x['result']['detail'].get('backend_residual_violations',0) for x in ok))
order=[]
for c in ['coupled','stiff_coupled']:
 for a in ['S','P1','Exp1','PeerD1','PeerM1']:
  p=sorted([x for x in fixed if x['case']==c and x['arm']==a],key=lambda x:x['N'])
  rates=[]
  for x,y in zip(p,p[1:]):
   u,v=x['result']['error'],y['result']['error']
   rates.append(math.log(u/v,2) if u is not None and v is not None and u>0 and v>0 else None)
  order.append(dict(case=c,arm=a,points=[(x['N'],x['result']['error'],x['result']['stop']) for x in p],orders=rates))
tp=[]
for a,b in [('Exp1','Exp4'),('PeerM1','PeerM4')]:
 p=[x for x in thread if x['arms']==[a,b]]
 ratios=[pts[x['case'],a,x['rtol']]['median_ns']/pts[x['case'],b,x['rtol']]['median_ns'] for x in p if x['both_success']]
 tp.append(dict(arms=[a,b],pairs=len(p),success_pairs=sum(x['both_success'] for x in p),success_bit_parity=sum(x['both_success'] and x['state_bit_identity'] for x in p),success_work_parity=sum(x['both_success'] and x['work_identity'] for x in p),median_t1_over_t4=st.median(ratios) if ratios else None))
out=dict(timing_authority='diagnostic_only',counts=dict(expected_groups=140,timed=len(runs),timed_success=sum(x['result']['success'] for x in runs),alloc=len(alloc),alloc_parity=sum(x['parity'] for x in alloc),thread=len(thread),fixed=len(fixed),fixed_success=sum(x['result']['success'] for x in fixed),source=len(sources)),summary=summary,points=list(pts.values()),matches=matches,thread=thread,thread_summary=tp,allocation=alloc,fixed=fixed,order=order,sources=sources)
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('COUNTS',out['counts'])
for a,x in summary.items():print('ARM',a,json.dumps(x,separators=(',',':')))
for m in matches:
 if m['ceiling']==1e-7:
  print('TARGET',m['case'],{a:(round(p['median_ns']/1e6,5),p['rtol'],p['result']['error'],p['result']['accepted']) if p else None for a,p in m['selected'].items()})
for a in arms:
 print('UNCOVERED',a,[(m['case'],m['ceiling']) for m in matches if not m['selected'][a]])
 print('INCOMPLETE',a,[(p['case'],p['rtol'],p['result']['final_time'],p['result']['stop']) for p in pts.values() if p['arm']==a and not p['successful'] and 'result'in p])
 rows=[x for x in alloc if x['arm']==a]
 print('ALLOC',a,[(x['case'],x['allocation']['requests'],x['allocation']['requested_bytes']) for x in rows])
for x in order:print('ORDER',x)
print('THREAD',tp)
