import collections,json,math,pathlib,statistics as st
P=pathlib.Path(__file__).resolve().parent
refs={c['id']:c for c in json.loads((P/'REFERENCES.json').read_text())['cases']}
tols=[1e-3,1e-5,1e-7,1e-9]
arms={c:['P1','C0','AQ','AC','AD','AR']+['LP'+str(i) for i in range(len(r['cells']))] for c,r in refs.items()}
expected={(c,a,t) for c in refs for a in arms[c] for t in tols}
def read(name,tag):
 p=P/name
 return [json.loads(l.split(tag+' ',1)[1]) for l in p.read_text().splitlines() if l.startswith(tag+' ')] if p.exists() else []
runs=read('native.log','VR2C_RUN');audits=read('native.log','VR2C_AUDIT');sources=read('native.log','VR2C_SOURCE');fft=read('fft.log','VR2C_FFT')
g=collections.defaultdict(list)
for r in runs:g[r['case'],r['arm'],r['rtol']].append(r)
ag={(r['case'],r['arm'],r['rtol']):r for r in audits};assert len(ag)==len(audits)
pts={}
for c,a,t in sorted(expected):
 rs=g[c,a,t];au=ag.get((c,a,t));complete=len(rs)==3 and {x['rep'] for x in rs}=={0,1,2}
 ok=complete and all(x['result']['success'] and x['result']['final_time']==refs[c]['tf'] for x in rs)
 p=dict(case=c,arm=a,rtol=t,n=len(rs),successful=ok,same_record=complete and all(x['result']==rs[0]['result'] for x in rs))
 if rs:
  p.update(result=rs[0]['result'],median_total_ns=st.median(x['setup_ns']+x['solve_ns'] for x in rs),median_solve_ns=st.median(x['solve_ns'] for x in rs))
  if ok:p['error_plus_proxy']=max(x['result']['error'] for x in rs)+refs[c]['reference_uncertainty_proxy']
 if au:
  p.update(audit=au['audit'],audit_parity=au['audit_parity'],allocation_parity=au['allocation_parity'],allocation=dict(setup=au['setup'],solve=au['solve'],probes=au['probes']))
  if rs:assert au['audit']['checks']==rs[0]['result']['completed_solves'],(c,a,t,au['audit'],rs[0]['result'])
 pts[c,a,t]=p
def valid(p):
 return p['successful'] and p['same_record'] and p.get('audit_parity') and p.get('allocation_parity') and p['audit']['failures']==0 and p['audit'].get('kernel_failures',0)==0
def ratios(x,b):
 a=x['result'];z=b['result'];w=a['work'];v=z['work']
 return dict(error_ratio=a['error']/max(z['error'],1e-300),attempt_ratio=a['attempts']/max(z['attempts'],1),jvp_ratio=w['jvp_calls']/max(v['jvp_calls'],1),orth_ratio=w['orthogonalization_inner_products']/max(v['orthogonalization_inner_products'],1),columns_ratio=w['linear_iterations']/max(v['linear_iterations'],1),failure_delta=a['linear_failures']-z['linear_failures'],speedup=b['median_total_ns']/x['median_total_ns'])
matches=[];same=[]
for c in refs:
 for eps in [1e-5,1e-7,1e-9]:
  m=dict(case=c,ceiling=eps,selected={})
  for a in arms[c]:
   pool=[p for p in pts.values() if p['case']==c and p['arm']==a and valid(p) and p['error_plus_proxy']<=eps]
   m['selected'][a]=min(pool,key=lambda p:p['median_total_ns']) if pool else None
  matches.append(m)
 for t in tols:
  b=pts[c,'P1',t];z=pts[c,'C0',t]
  for a in arms[c][1:]:
   p=pts[c,a,t]
   if p['successful'] and b['successful']:
    same.append(dict(case=c,arm=a,rtol=t,**ratios(p,b),vs_C0=ratios(p,z) if z['successful'] else None))
summary={}
for a in ['P1','C0','LP0','LP1','LP2','AQ','AC','AD','AR']:
 p=[x for x in pts.values() if x['arm']==a];succ=[x for x in p if x['successful']];aa=[x for x in p if 'audit' in x];q=[x for x in same if x['arm']==a]
 mm=[dict(case=m['case'],ceiling=m['ceiling'],**ratios(m['selected'][a],m['selected']['P1']),vs_C0=ratios(m['selected'][a],m['selected']['C0']) if m['selected']['C0'] else None) for m in matches if a!='P1' and m['selected'].get(a) and m['selected']['P1']]
 probes=[r for x in aa for r in x['allocation']['probes']]
 med=lambda k:st.median(x[k] for x in mm) if mm else None
 s=dict(groups=len(p),success=len(succ),valid=sum(bool(valid(x)) for x in p),audits=len(aa),checks=sum(x['audit']['checks'] for x in aa),violations=sum(x['audit']['failures']+x['audit'].get('kernel_failures',0) for x in aa),probes=len(probes),zero_alloc=sum(x['allocation']['requests']==0 for x in probes),probe_success=sum(x['success'] for x in probes),matched=len(mm),expected_matched=len(p)*3//4,median_speedup=med('speedup'),median_jvp_ratio=med('jvp_ratio'),median_orth_ratio=med('orth_ratio'),median_columns_ratio=med('columns_ratio'),max_error_ratio=max((x['error_ratio'] for x in q),default=None),max_attempt_ratio=max((x['attempt_ratio'] for x in q),default=None),worst_linear_failure_delta=max((x['failure_delta'] for x in q),default=None),total_jvp=sum(x['result']['work']['jvp_calls'] for x in succ),total_columns=sum(x['result']['work']['linear_iterations'] for x in succ),total_orth=sum(x['result']['work']['orthogonalization_inner_products'] for x in succ),total_pc=sum(x['result']['work']['preconditioner_apps'] for x in succ),total_factor=sum(x['result']['work']['direct_factorizations'] for x in succ),total_csc=sum(x['result'].get('client_stats',{}).get('line_value_evaluations',0) for x in succ))
 if a!='P1':
  ss=[x['result'].get('client_stats',{}) for x in succ]
  s.update({k:sum(x.get(k,0) for x in ss) for k in ['line_selections','line_row_entries','line_value_comparisons','line_factor_requests','line_factor_reuses','line_direct_attempts','line_direct_accepts','line_direct_refusals']})
  s['axis_counts']=[sum(x.get('line_axis_attempts',[0,0,0])[j] for x in ss) for j in range(3)]
  full=len(mm)==s['expected_matched']
  ch=dict(complete_residual=s['valid']==len(p),all_targets=full,same_tol_accuracy=len(q)==len(p) and s['max_error_ratio']<=3,attempts=len(q)==len(p) and s['max_attempt_ratio']<=1.2,linear_failures=len(q)==len(p) and s['worst_linear_failure_delta']<=0,zero_alloc=s['probes']==s['zero_alloc']==s['probe_success']==3*len(p),work_reduction=full and s['median_jvp_ratio']<1 and s['median_orth_ratio']<1,diagnostic_speed=full and s['median_speedup']>=1.15)
  s.update(gates=ch,admitted=all(ch.values()))
 summary[a]=s
reuse=[]
for c in refs:
 for t in tols:
  x=pts[c,'AR',t];b=pts[c,'AD',t]
  if not (x['successful'] and b['successful']):continue
  ar=x['result'];ad=b['result'];aw=ar['work'];bw=ad['work'];ss=ar['client_stats']
  reuse.append(dict(case=c,rtol=t,error_metric_identical=ar['error']==ad['error'],nonfactor_counters_identical=all(aw.get(k,0)==bw.get(k,0) for k in set(aw)|set(bw) if k!='direct_factorizations'),factor_reduction=bw['direct_factorizations']-aw['direct_factorizations'],reported_reuse=ss['line_factor_reuses'],time_ratio=b['median_total_ns']/x['median_total_ns']))
fftg=collections.defaultdict(list)
for x in fft:fftg[x['case'],x['rtol']].append(x)
fftp=[]
for (c,t),rs in sorted(fftg.items()):
 ok=len(rs)==3 and all(x['result']['success'] and x['result']['final_time']==refs[c]['tf'] and x['result']['report']['max_backward_error']<=1e-10 for x in rs)
 p=dict(case=c,arm='FFT',rtol=t,n=len(rs),successful=ok,same_record=len(rs)==3 and all(x['result']==rs[0]['result'] for x in rs),result=rs[0]['result'],median_total_ns=st.median(x['setup_ns']+x['solve_ns'] for x in rs))
 if ok:p['error_plus_proxy']=max(x['result']['error'] for x in rs)+refs[c]['reference_uncertainty_proxy']
 fftp.append(p)
for m in matches:
 if m['case'] not in ['line_p129','periodic2','sphere']:continue
 pool=[p for p in fftp if p['case']==m['case'] and p['successful'] and p['error_plus_proxy']<=m['ceiling']]
 m['fft']=min(pool,key=lambda p:p['median_total_ns']) if pool else None
out=dict(timing_authority='diagnostic_only',counts=dict(expected_groups=len(expected),timed=len(runs),audit=len(audits),source=len(sources),fft=len(fft)),summary=summary,points=list(pts.values()),same_tolerance=same,matches=matches,sources=sources,reuse=reuse,fft_points=fftp)
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('COUNTS',out['counts'])
for a,s in summary.items():print('ARM',a,json.dumps(s,separators=(',',':')))
print('REUSE',len(reuse),'scalar_error_identity',sum(r['error_metric_identical'] for r in reuse),'work_identity',sum(r['nonfactor_counters_identical'] for r in reuse),'factors_saved',sum(r['factor_reduction'] for r in reuse),'reported',sum(r['reported_reuse'] for r in reuse),'median_time_ratio',st.median(r['time_ratio'] for r in reuse) if reuse else None)
for m in matches:
 if m['ceiling']==1e-7:
  print('TARGET',m['case'],{a:(round(p['median_total_ns']/1e6,5),p['rtol'],p['result']['error'],p['result']['work']['jvp_calls'],p['result']['work']['linear_iterations']) if p else None for a,p in m['selected'].items()},'FFT',round(m['fft']['median_total_ns']/1e6,5) if m.get('fft') else None)
for a in ['AQ','AC','AD','AR']:
 print('NEGATIVE',a,[(x['case'],x['rtol'],round(x['error_ratio'],3),x['failure_delta']) for x in same if x['arm']==a and (x['error_ratio']>3 or x['failure_delta']>0)])
 print('UNCOVERED',a,[(m['case'],m['ceiling']) for m in matches if not m['selected'][a]])
print('AUDIT_TOTAL',sum(x['checks'] for x in summary.values()),'VIOLATIONS',sum(x['violations'] for x in summary.values()))
