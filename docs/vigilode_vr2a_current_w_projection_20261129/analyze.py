"""Analyze all measured points, no posthoc gate changes."""
import collections,json,math,pathlib,statistics as st
P=pathlib.Path(__file__).resolve().parent
prior=P.parent/'vigilode_vr1b_adaptive_krylov_20261129'
refs={c['id']:c for c in json.loads((prior/'REFERENCES.json').read_text())['cases']}
old=json.loads((prior/'RESULTS.json').read_text())
oldp={(r['case'],r['rtol']):r for r in old['points'] if r['arm']=='P1'}
arms=['P1','R1G9','R3G9','R7G9','R3G5'];tols=[1e-3,1e-5,1e-7,1e-9]
expected={(c,a,t) for c in refs for a in arms for t in tols}
def read(n,m):
    p=P/n
    return [json.loads(l.split(m+' ',1)[1]) for l in p.read_text().splitlines() if l.startswith(m+' ')] if p.exists() else []
runs=read('native.log','VR2A_RUN');audits=read('native.log','VR2A_AUDIT');sources=read('native.log','VR2A_SOURCE')
cusp=[r for a in arms for r in read('cusp-'+a+'.log','VR2A_CUSP')]
g=collections.defaultdict(list)
for r in runs:g[r['case'],r['arm'],r['rtol']].append(r)
ag={(r['case'],r['arm'],r['rtol']):r for r in audits}
assert len(ag)==len(audits)
points={}
for c,a,t in sorted(expected):
    rs=g[c,a,t];au=ag.get((c,a,t));complete=len(rs)==3 and {r['rep'] for r in rs}=={0,1,2}
    success=complete and all(r['result']['success'] and r['result']['final_time']==refs[c]['tf'] for r in rs)
    p=dict(case=c,arm=a,rtol=t,n=len(rs),successful=success,same_record=complete and all(r['result']==rs[0]['result'] for r in rs))
    if rs:
        p.update(median_total_ns=st.median(r['setup_ns']+r['solve_ns'] for r in rs),median_solve_ns=st.median(r['solve_ns'] for r in rs),result=rs[0]['result'])
        if success:p['error_plus_proxy']=max(r['result']['error'] for r in rs)+refs[c]['reference_uncertainty_proxy']
    if au:
        p.update(audit=au['audit'],audit_parity=au['audit_parity'],allocation_parity=au['allocation_parity'],allocation={'setup':au['setup'],'solve':au['solve'],'attempt_probes':au['attempt_probes']})
        if rs:
            assert au['audit']['statistics']==rs[0]['result']['stage_stats']
            assert au['audit']['reconstructed_checks']==au['audit']['kernel_records']==au['audit']['statistics']['completed_solves']
    points[c,a,t]=p
def admitted(p):
    return p['successful'] and p['same_record'] and p.get('audit_parity',False) and p.get('allocation_parity',False) and p['audit']['kernel_violations']==p['audit']['reconstructed_failures']==0
matches=[]
for c in refs:
 for eps in [1e-5,1e-7,1e-9]:
    m={'case':c,'ceiling':eps,'selected':{}}
    for a in arms:
        pool=[p for p in points.values() if p['case']==c and p['arm']==a and admitted(p) and p['error_plus_proxy']<=eps]
        m['selected'][a]=min(pool,key=lambda p:p['median_total_ns']) if pool else None
    matches.append(m)
def ratios(x,b):
    xr=x['result'];br=b['result'];w=xr['work'];v=br['work']
    return dict(error_ratio=xr['error']/max(br['error'],1e-300),attempt_ratio=xr['attempts']/max(br['attempts'],1),jvp_ratio=w['jvp_calls']/max(v['jvp_calls'],1),orth_ratio=w['orthogonalization_inner_products']/max(v['orthogonalization_inner_products'],1),update_ratio=w['orthogonalization_vector_updates']/max(v['orthogonalization_vector_updates'],1),columns_ratio=w['linear_iterations']/max(v['linear_iterations'],1),budget_delta=xr['stage_stats']['budget_exhausted_solves']-br['stage_stats']['budget_exhausted_solves'],speedup=b['median_total_ns']/x['median_total_ns'])
same=[]
for c in refs:
 for t in tols:
    b=points[c,'P1',t]
    for a in arms[1:]:
        p=points[c,a,t]
        if p['successful'] and b['successful']:
            same.append(dict(case=c,rtol=t,arm=a,**ratios(p,b)))
cb={x['arm']:x for x in cusp}
summary={}
for a in arms:
    pp=[p for p in points.values() if p['arm']==a]
    aa=[p for p in pp if 'audit' in p]
    successful=[p for p in pp if p['successful']]
    q=[r for r in same if r['arm']==a]
    m=[dict(case=r['case'],ceiling=r['ceiling'],**ratios(r['selected'][a],r['selected']['P1'])) for r in matches if a!='P1' and r['selected'][a] and r['selected']['P1']]
    probes=[r for p in aa for r in p['allocation']['attempt_probes']]
    med=lambda k:st.median(r[k] for r in m) if m else None
    rr=dict(groups=len(pp),success_groups=len(successful),audit_groups=len(aa),admitted_groups=sum(admitted(p) for p in pp),audit_checks=sum(p['audit']['reconstructed_checks'] for p in aa),audit_failures=sum(p['audit']['reconstructed_failures'] for p in aa),kernel_violations=sum(p['audit']['kernel_violations'] for p in aa),probes=len(probes),zero_alloc_probes=sum(r['allocation']['requests']==0 for r in probes),probe_success=sum(r['success'] for r in probes),cusp_budget=cb[a]['stage_stats']['budget_exhausted_solves'] if a in cb else None,cusp_attempts=cb[a]['attempts'] if a in cb else None,total_jvp=sum(p['result']['work']['jvp_calls'] for p in successful),total_columns=sum(p['result']['work']['linear_iterations'] for p in successful),total_orth=sum(p['result']['work']['orthogonalization_inner_products'] for p in successful),projection_calls=sum(p['result']['work']['recycle_projection_calls'] for p in successful),projection_accepted=sum(p['result']['work']['recycle_same_operator_uses'] for p in successful),basis_updates=sum(p['result']['work']['recycle_updates'] for p in successful),basis_dropped=sum(p['result']['work']['recycle_dropped_vectors'] for p in successful),matched_count=len(m),median_speedup=med('speedup'),median_jvp_ratio=med('jvp_ratio'),median_orth_ratio=med('orth_ratio'),median_update_ratio=med('update_ratio'),max_error_ratio=max((x['error_ratio'] for x in q),default=None),max_attempt_ratio=max((x['attempt_ratio'] for x in q),default=None),worst_budget_delta=max((x['budget_delta'] for x in q),default=None),projection_bytes_max=max((p['result']['projection_bytes'] for p in successful),default=None))
    if a!='P1':
        checks={'complete_and_residual':rr['admitted_groups']==32,'all_targets_covered':len(m)==24,'same_tol_error_ratio':len(q)==32 and rr['max_error_ratio']<=3,'attempt_ratio':len(q)==32 and rr['max_attempt_ratio']<=1.2,'budget':len(q)==32 and rr['worst_budget_delta']<=0 and a in cb and 'P1' in cb and cb[a]['stage_stats']['budget_exhausted_solves']<=cb['P1']['stage_stats']['budget_exhausted_solves'],'cusp_endpoint_residual':a in cb and cb[a]['success'] and cb[a]['audit']['reconstructed_failures']==cb[a]['audit']['kernel_violations']==0,'zero_alloc':rr['probes']==rr['zero_alloc_probes']==rr['probe_success']==64,'matched_jvp_orth_reduction':len(m)==24 and rr['median_jvp_ratio']<1 and rr['median_orth_ratio']<1,'diagnostic_speedup':len(m)==24 and rr['median_speedup']>=1.15}
        rr['checks']=checks;rr['all_scoped_diagnostics']=all(checks.values())
    summary[a]=rr
prior_parity=sum(p['successful'] and p['result']['error']==oldp[c,t]['result']['error'] and p['result']['work']==oldp[c,t]['result']['work'] for (c,a,t),p in points.items() if a=='P1')
result=dict(timing_authority='diagnostic_only',counts=dict(timed=len(runs),expected_timed=480,audit=len(audits),expected_audit=160,cusp=len(cusp),source=len(sources),prior_P1_parity=prior_parity),summary=summary,points=list(points.values()),same_tol=same,matches=matches,cusp=cusp,sources=sources)
(P/'RESULTS.json').write_text(json.dumps(result,indent=2,allow_nan=False)+'\n')
print('COUNTS',result['counts'])
for a,r in summary.items():print('ARM',a,json.dumps(r,separators=(',',':')))
for x in cusp:print('CUSP',x['arm'],x['success'],x['attempts'],x['stage_stats']['budget_exhausted_solves'],x['audit']['reconstructed_failures'],x['work']['jvp_calls'],x['work']['orthogonalization_inner_products'])
for x in same:
 if x['error_ratio']>3 or x['attempt_ratio']>1.2 or x['budget_delta']>0:print('NEGATIVE',x)
for r in matches:
 if r['ceiling']==1e-7:
    print('TARGET',r['case'],{a:(round(p['median_total_ns']/1e6,5),p['rtol'],p['result']['error'],p['result']['work']['jvp_calls']) if p else None for a,p in r['selected'].items()})
