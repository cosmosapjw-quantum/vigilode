import collections as C, json, pathlib, statistics as S, sys, struct
b=pathlib.Path(sys.argv[1]); out=pathlib.Path(sys.argv[2])
root=pathlib.Path(__file__).resolve().parents[2]
refs=json.loads((root/'docs/vigilode_mid_adversarial_20261129/MID_SUMMARY.json').read_text())['reference_status']
lrrefs={x['id']:x['reference_uncertainty_proxy'] for x in json.loads((b/'LR_REFERENCES.json').read_text())['cases']}
def read(file,tag):
 return [json.loads(s.split(' ',1)[1]) for s in (b/file).read_text().splitlines() if s.startswith(tag+' ')]
def reduce(rows,key):
 g=C.defaultdict(list)
 for x in rows:g[(key(x),x['arm'],x['rtol'])].append(x)
 a=[]
 for (k,arm,tol),v in sorted(g.items(),key=lambda z:str(z[0])):
  assert len(v)==3 and sorted(x['rep'] for x in v)==[0,1,2]
  x=next(x for x in v if x['rep']==0); r=x['result']
  assert all(q['result']['success']==r['success'] for q in v)
  a.append(dict(case=k,arm=arm,tol=tol,ns=S.median(q['ns'] for q in v),error=x.get('error',r.get('error')),success=r['success'],work=r['work'],stages=r.get('stages'),callbacks=x.get('callbacks'),callback_jvp=r.get('callback_jvp'),route=r.get('route'),attempts=r.get('attempts'),parity=all(q.get('parity') is not False for q in v)))
 return a
ceilings=(1e-5,1e-7,1e-9)
def match(rows,proxy,arms,baseline):
 cases=sorted(set(x['case'] for x in rows)&set(proxy),key=str)
 result={}
 for arm in arms:
  ratios=[]; qualifies=0; shared=0; worst=[]; n=0
  for case in cases:
   for e in ceilings:
    valid={}
    for a in set(x['arm'] for x in rows if x['case']==case):
     eligible=[x for x in rows if x['case']==case and x['arm']==a and x['success'] and x['error'] is not None and x['error']+proxy[case]<=e]
     if eligible:valid[a]=min(x['ns'] for x in eligible)
    n+=1
    if arm in valid:
     qualifies+=1;worst.append(valid[arm]/min(valid.values()))
     if baseline in valid:shared+=1;ratios.append(valid[baseline]/valid[arm])
  result[arm]=dict(coverage=qualifies,targets=n,shared=shared,median_speedup=S.median(ratios) if ratios else None,worst_vs_observed_best=max(worst) if worst else None)
 return result
def summary(rows):
 return {a:dict(groups=len(v),success=sum(x['success'] for x in v),parity=sum(x['parity'] for x in v),jvp=sum(x['work'].get('jvp_calls',0) for x in v),jvp_vectors=sum(x['work'].get('jvp_vectors',0) for x in v),rhs=sum(x['work'].get('rhs_calls',0) for x in v),jacobian_matvecs=sum(x['work'].get('jacobian_matvecs',0) for x in v),direct_factors=sum(x['work'].get('direct_factorizations',0) for x in v),attempts=sum(x['attempts'] or 0 for x in v),callback_jvp=sum(x['callback_jvp'] or 0 for x in v),stages={k:sum((x['stages'] or {}).get(k,0) for x in v) for k in ['factor_attempts','factor_successes','factor_refusals','screen_refusals','direct_attempts','direct_passes','direct_refusals','fallback_solves','fallback_factors','residual_checks']}) for a in sorted(set(x['arm'] for x in rows)) for v in [[x for x in rows if x['arm']==a]]}
R={}
for f in ['lr.log','lr_screen.log']:
 raw=read(f,'VR5B_LR'); rows=reduce(raw,lambda x:x['case']); audits=read(f,'VR5B_AUDIT'); probes=read(f,'VR5B_PROBE')
 R[f]=dict(runs=len(raw),summary=summary(rows),match=match(rows,lrrefs,['LR','P1','DENSE'],'P1'),audit_checks=sum(x['checks'] for x in audits),audit_fail=sum(x['failures'] for x in audits),audit_max=max(x['max_ratio'] for x in audits),probes=len(probes),probe_zero=sum(x['alloc']['requests']==0 for x in probes),dense_residual_max=max(x['dense_residual_inf'] for x in probes),rows=rows)
old={(x['case'],x['rtol'],x['arm'],x['rep']):x['result'] for x in read('lr.log','VR5B_LR')}
new={(x['case'],x['rtol'],x['arm'],x['rep']):x['result'] for x in read('lr_screen.log','VR5B_LR')}
assert old.keys()==new.keys()
R['screen_parity']={'state_bits_equal':sum(struct.pack(f"{len(a['state'])}d",*a['state'])==struct.pack(f"{len(new[k]['state'])}d",*new[k]['state']) for k,a in old.items()),'total':len(old),'work_except_factor_equal':sum({i:j for i,j in a['work'].items() if i!='direct_factorizations'}=={i:j for i,j in new[k]['work'].items() if i!='direct_factorizations'} for k,a in old.items())}
raw=sum((read(f,'VR5B_GENERAL') for f in ['general_canonical_strict.log','general_spatial.log']),[]);rows=reduce(raw,lambda x:x['case'])
orig={k:x['original_proxy'] for k,x in refs.items() if x['original_pass']};fine={k:x['fine_proxy'] for k,x in refs.items() if x['fine_pass'] and x['fine_same_reference_bits']}
arms=['RELEASE','DIRECT','ADAPT','P1']; rr={(x['case'],x['rtol'],x['arm'],x['rep']):x for x in raw}
comp=[]
for x in raw:
 if x['arm']!='RELEASE':continue
 route='DIRECT' if x['n']<=8 else 'ADAPT'
 y=rr[x['case'],x['rtol'],route,x['rep']]
 comp.append((x.get('state')==y.get('state'),x['result']['work']==y['result']['work'],x['callbacks']==y['callbacks'],x['result']['success']==y['result']['success'],x['case'],route,x['result']['route']))
R['general']=dict(runs=len(raw),summary=summary(rows),original=match(rows,orig,arms,'P1'),fine=match(rows,fine,arms,'P1'),fine_vs_direct=match(rows,fine,arms,'DIRECT'),parity=dict(total=len(comp),state_equal=sum(x[0] for x in comp),work_equal=sum(x[1] for x in comp),callbacks_equal=sum(x[2] for x in comp),success_equal=sum(x[3] for x in comp),mismatch=[x for x in comp if not all(x[:4])]),rows=rows)
raw=read('math.log','VR5B_COLOR');rows=reduce(raw,lambda x:x['case'])
R['color']=dict(runs=len(raw),summary=summary(rows),match=match(rows,{x['case']:x['proxy'] for x in raw},['COLOR','BAND','P1'],'P1'),rows=rows)
raw=read('math.log','VR5B_LAWSON');rows=reduce(raw,lambda x:f"w{x['omega']}-g{x['g']}")
R['lawson']=dict(runs=len(raw),summary=summary(rows),match_dopri=match(rows,{x['case']:1e-13 for x in rows},['LAWSON','DOPRI','DIRECT'],'DOPRI'),match_direct=match(rows,{x['case']:1e-13 for x in rows},['LAWSON','DOPRI','DIRECT'],'DIRECT'),probes=read('math.log','VR5B_LPROBE'),fallback_probe=read('math.log','VR5B_FALLBACK_PROBE'),rows=rows)
out.write_text(json.dumps(R,indent=2)+'\n')
print(json.dumps({k:{a:c for a,c in v.items() if a!='rows'} for k,v in R.items()},indent=2))
