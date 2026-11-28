import collections,json,math,pathlib,statistics as st
P=pathlib.Path(__file__).resolve().parent
def read(name,marker):
    p=P/name
    if not p.exists():return []
    return [json.loads(l.split(marker+' ',1)[1]) for l in p.read_text().splitlines() if l.startswith(marker+' ')]
refs={c['id']:c for c in json.loads((P/'REFERENCES.json').read_text())['cases']}
tols=[1e-3,1e-5,1e-7,1e-9];arms=['S','P1','P2']
expected={(c,a,t) for c in refs for a in arms for t in tols}
runs=read('native.log','VR1B_RUN');audits=read('native.log','VR1B_AUDIT')
sources=read('native.log','VR1B_SOURCE');ext=read('external.log','VR1B_EXT')
cusp=[v for a in arms for v in read('cusp-'+a+'.log','VR1B_CUSP')]
groups=collections.defaultdict(list)
for r in runs:groups[r['case'],r['arm'],r['rtol']].append(r)
ag={(r['case'],r['arm'],r['rtol']):r for r in audits}
assert len(ag)==len(audits)
points=[]
for c,a,t in sorted(expected):
    rs=groups[c,a,t]; au=ag.get((c,a,t))
    complete=len(rs)==3 and {x['rep'] for x in rs}=={0,1,2}
    ok=complete and all(x['result']['success'] and x['result']['final_time']==refs[c]['tf'] for x in rs)
    same=complete and all(x['result']==rs[0]['result'] for x in rs)
    p={'case':c,'arm':a,'rtol':t,'n':len(rs),'successful':ok,'same_result_record':same}
    if rs:
        p.update(median_total_ns=st.median(x['setup_ns']+x['solve_ns'] for x in rs),median_solve_ns=st.median(x['solve_ns'] for x in rs),result=rs[0]['result'])
        if ok:p['error_plus_proxy']=max(x['result']['error'] for x in rs)+refs[c]['reference_uncertainty_proxy']
    if au:
        p['audit']=au['audit'];p['audit_parity']=au['audit_parity'];p['allocation_parity']=au['allocation_parity'];p['allocation']={'setup':au['setup'],'solve':au['solve'],'attempt_probes':au['attempt_probes']}
        if rs:
            assert au['audit']['statistics']==rs[0]['result']['stage_stats']
            assert au['audit']['reconstructed_checks']==au['audit']['kernel_records']==au['audit']['statistics']['completed_solves']
    points.append(p)
matches=[]
for c in refs:
    for eps in [1e-5,1e-7,1e-9]:
        m={'case':c,'ceiling':eps,'selected':{}}
        for a in arms:
            candidates=[p for p in points if p['case']==c and p['arm']==a and p['successful'] and p['error_plus_proxy']<=eps and p.get('audit_parity') and p['audit']['kernel_violations']==0 and p['audit']['reconstructed_failures']==0]
            m['selected'][a]=min(candidates,key=lambda p:p['median_total_ns']) if candidates else None
        base=m['selected']['S'];m['speedup']={a:base['median_total_ns']/p['median_total_ns'] for a,p in m['selected'].items() if a!='S' and base and p}
        matches.append(m)
rows=[]
for c in refs:
 for t in tols:
    a={p['arm']:p for p in points if p['case']==c and p['rtol']==t}
    if all(p['successful'] and 'audit' in p for p in a.values()):
        s=a['S']['result'];r={'case':c,'rtol':t,'comparisons':{}}
        for arm in ['P1','P2']:
            x=a[arm]['result']
            r['comparisons'][arm]={'jvp_ratio':x['work']['jvp_calls']/max(1,s['work']['jvp_calls']),'column_ratio':x['work']['linear_iterations']/max(1,s['work']['linear_iterations']),'attempt_ratio':x['attempts']/max(1,s['attempts']),'error_ratio':x['error']/max(1e-300,s['error']),'budget_exhaustion_delta':x['stage_stats']['budget_exhausted_solves']-s['stage_stats']['budget_exhausted_solves']}
        rows.append(r)
out={'timing_authority':'diagnostic_only','points':points,'matches':matches,'same_tolerance':rows,'sources':sources,'cusp':cusp,'external':ext,'counts':{'expected_groups':len(expected),'timed':len(runs),'timed_success':sum(x['result']['success'] for x in runs),'audit':len(audits),'external':len(ext),'external_success':sum(x['success'] for x in ext),'cusp':len(cusp),'complete_groups':sum(p['successful'] and 'audit' in p for p in points),'record_identity_groups':sum(p['same_result_record'] for p in points),'audit_parity':sum(p.get('audit_parity',False) for p in points),'alloc_parity':sum(p.get('allocation_parity',False) for p in points)}}
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('COUNTS',out['counts'])
print('AUDIT',sum(x['audit']['reconstructed_checks'] for x in audits),sum(x['audit']['reconstructed_failures'] for x in audits),max((x['audit']['reconstructed_max_ratio'] for x in audits),default=0),sum(x['audit']['kernel_records'] for x in audits),sum(x['audit']['kernel_violations'] for x in audits))
for x in audits:
 if x['audit']['reconstructed_failures'] or x['audit']['kernel_violations']:print('RESIDUAL_FAIL',x['case'],x['arm'],x['rtol'],x['audit'])
for a in arms:
 p=[x for x in points if x['arm']==a and x['successful'] and 'audit' in x];aa=[x for x in audits if x['arm']==a];m=[(r['case'],r['ceiling'],r['speedup'][a]) for r in matches if a in r['speedup']]
 print('ARM',a,'groups',len(p),'columns',sum(x['result']['work']['linear_iterations'] for x in p),'JVP',sum(x['result']['work']['jvp_calls'] for x in p),'attempts',sum(x['result']['attempts'] for x in p),'budget exhausted',sum(x['result']['stage_stats']['budget_exhausted_solves'] for x in p),'median speedup',st.median(z[2] for z in m) if m else None,'covered speedups',len(m))
 for fresh in [True,False]:
    probes=[q for x in aa for q in x['attempt_probes'] if q['fresh']==fresh]
    print('ALLOC_PROBE',a,fresh,'success',sum(q['success'] for q in probes),'zero',sum(q['allocation']['requests']==0 for q in probes),'total',len(probes),'max',max((q['allocation']['requests'] for q in probes),default=0))
for r in matches:
 if r['ceiling']==1e-7:
    print('TARGET',r['case'],{a:(round(p['median_total_ns']/1e6,5),p['rtol'],p['result']['error'],p['result']['attempts']) if p else None for a,p in r['selected'].items()},r['speedup'])
for a in cusp:
 print('CUSP',a['arm'],a['success'],a['attempts'],a['stage_stats']['budget_exhausted_solves'],a['audit']['reconstructed_checks'],a['audit']['reconstructed_failures'])
print('BUDGET_WORSE',[(r['case'],r['rtol'],a,q['budget_exhaustion_delta']) for r in rows for a,q in r['comparisons'].items() if q['budget_exhaustion_delta']>0])
