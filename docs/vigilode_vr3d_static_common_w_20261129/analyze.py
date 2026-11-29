import json,pathlib,statistics as st,collections,math
P=pathlib.Path(__file__).resolve().parent
refs={x['id']:x for x in json.loads((P.parent/'vigilode_vr3a_causal_depth_20261129'/'REFERENCES.json').read_text())['cases']}
tols=[1e-3,1e-5,1e-7,1e-9]
def read(file,tag):
 p=P/file;return [json.loads(l.split(tag+' ',1)[1])for l in p.read_text().splitlines()if l.startswith(tag+' ')] if p.exists() else []
def dataset(file,tag,arms):
 runs=read(file,tag+'_RUN');audits=read(file,tag+'_AUDIT');threads=read(file,tag+'_THREAD');sources=read(file,tag+'_SOURCE')
 g=collections.defaultdict(list)
 for r in runs:g[r['case'],r['arm'],r['rtol']].append(r)
 au={(x['case'],x['arm'],x['rtol']):x for x in audits}
 pts={}
 for c in refs:
  for a in arms:
   for t in tols:
    r=g[c,a,t];complete=len(r)==3 and {x['rep']for x in r}=={0,1,2}
    ok=complete and all(x['result']['success']for x in r);parity=complete and all(x['parity']is True for x in r if x['rep'])
    p=dict(case=c,arm=a,rtol=t,repeats=len(r),success=ok,repeat_parity=parity)
    if r:
     p.update(result=r[0]['result'],median_ns=st.median(x['elapsed_ns']for x in r))
     if ok:p['error_plus_proxy']=max(x['result']['error']for x in r)+refs[c]['reference_uncertainty_proxy']
    if (c,a,t)in au:p['audit']=au[c,a,t]
    pts[c,a,t]=p
 matches=[]
 for c in refs:
  for e in [1e-5,1e-7,1e-9]:
   sel={}
   for a in arms:
    v=[p for p in pts.values()if p['case']==c and p['arm']==a and p['success']and p['repeat_parity']and p['error_plus_proxy']<=e and (a in ['S','P1']or p.get('audit',{}).get('parity') and p['audit']['audit']['violations']==0)]
    sel[a]=min(v,key=lambda p:p['median_ns'])if v else None
   matches.append(dict(case=c,ceiling=e,selected=sel))
 summary={}
 for a in arms:
  p=[x for x in pts.values()if x['arm']==a];ok=[x for x in p if x['success']]
  mm=[(x['selected'][a],x['selected']['P1'],x['selected']['S'])for x in matches if x['selected'][a]and x['selected']['P1']and x['selected']['S']]
  q=[(x,pts[x['case'],'P1',x['rtol']])for x in ok if pts[x['case'],'P1',x['rtol']]['success']]
  med=lambda x:st.median(x)if x else None
  s=dict(groups=len(p),success_groups=len(ok),repeat_parity_groups=sum(x['repeat_parity']for x in p),targets=sum(x['selected'][a]is not None for x in matches),matched=len(mm),median_speedup_p1=med([b['median_ns']/x['median_ns']for x,b,_ in mm]),median_speedup_s=med([b['median_ns']/x['median_ns']for x,_,b in mm]),median_accepted_ratio=med([x['result']['accepted']/b['result']['accepted']for x,b,_ in mm]),median_jvp_ratio=med([x['result']['work']['jvp_calls']/max(1,b['result']['work']['jvp_calls'])for x,b,_ in mm]),max_same_tol_error_ratio=max((x['result']['error']/max(1e-300,b['result']['error'])for x,b in q),default=None),max_extra_linear_failures=max((x['result']['work']['linear_solve_failures']-b['result']['work']['linear_solve_failures']for x,b in q),default=None),total_success_jvp=sum(x['result']['work']['jvp_calls']for x in ok),total_success_columns=sum(x['result']['work']['linear_iterations']for x in ok),total_success_rhs=sum(x['result']['work']['rhs_calls']for x in ok),total_success_orth=sum(x['result']['work']['orthogonalization_inner_products']for x in ok),incomplete=[dict(case=x['case'],rtol=x['rtol'],stop=x['result']['stop'],final_time=x['result']['final_time'],attempts=x['result']['attempts'])for x in p if not x['success']and 'result'in x])
  if a not in ['S','P1']:
   aa=[x['audit']for x in p if 'audit'in x]
   s.update(checks=sum(x['audit']['checks']for x in aa),violations=sum(x['audit']['violations']for x in aa),audit_parity=sum(x['parity']for x in aa),warm_probes=len(aa),warm_success=sum(x['warm_success']for x in aa),zero_alloc=sum(x['allocation']['requests']==0 for x in aa),max_residual_ratio=max((x['audit']['max_ratio']for x in aa),default=0))
   gates={'all_targets':s['targets']==15,'no_extra_linear_failures':len(q)==20 and s['max_extra_linear_failures']<=0,'same_tol_error':len(q)==20 and s['max_same_tol_error_ratio']<=3,'median_step_ratio':s['median_accepted_ratio'] is not None and s['median_accepted_ratio']<=1.2,'median_jvp':s['median_jvp_ratio'] is not None and s['median_jvp_ratio']<1,'median_speedup':s['median_speedup_p1'] is not None and s['median_speedup_p1']>=1.15,'all_warm_zero':s['warm_probes']==s['warm_success']==s['zero_alloc']==20,'audit':s['audit_parity']==20 and s['violations']==0}
   s.update(gates=gates,admitted=all(gates.values()))
  summary[a]=s
 th=[]
 for a in arms:
  if not a.endswith('T1'):continue
  b=a[:-1]+'3';rr=[x for x in threads if x['arms']==[a,b]]
  th.append({'arms':[a,b],'pairs':len(rr),'bits_work_identical':sum(x['bits']and x['work']for x in rr),'successful_pairs':sum(x['both_success']for x in rr),'median_t1_t3':med([pts[x['case'],a,x['rtol']]['median_ns']/pts[x['case'],b,x['rtol']]['median_ns']for x in rr if x['both_success']])})
 return dict(counts={'timed':len(runs),'timed_success':sum(x['result']['success']for x in runs),'audits':len(audits),'thread_pairs':len(threads),'sources':len(sources),'checks':sum(x['audit']['checks']for x in audits),'violations':sum(x['audit']['violations']for x in audits),'audit_parity':sum(x['parity']for x in audits),'warm_success':sum(x['warm_success']for x in audits),'zero_alloc':sum(x['allocation']['requests']==0 for x in audits)},summary=summary,points=list(pts.values()),matches=matches,thread_summary=th,sources=sources)
main=dataset('native.log','VR3D',['S','P1','RADAUT1','RADAUT3','GAUSST1','GAUSST3','D6T1','D6T3'])
ll=dataset('ll_native.log','VR3DLL',['P1','S','D6LLT1','D6LLT3'])
out=dict(timing_authority='diagnostic_only',main=main,supplement=ll,fixed=read('fixed.log','VR3D_FIXED'))
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
for label,data in [('MAIN',main),('LL',ll)]:
 print(label,data['counts'])
 for a,s in data['summary'].items():print(a,json.dumps(s,separators=(',',':')))
 for m in data['matches']:
  if m['ceiling']==1e-7:print('TARGET',m['case'],{a:(round(x['median_ns']/1e6,5),x['result']['error'],x['result']['accepted'])if x else None for a,x in m['selected'].items()})
 print('THREAD',data['thread_summary'])
