"""Read actual results, retain refusals, compare measured common error ceilings."""
import collections,json,math,pathlib,statistics as st
P=pathlib.Path(__file__).resolve().parent
def read(p,marker):
    return [json.loads(l.split(marker+' ',1)[1]) for l in p.read_text().splitlines() if l.startswith(marker+' ')]
cases={c['id']:c for c in json.loads((P/'REFERENCES.json').read_text())['cases']}
native=read(P/'native.log','VR1_RUN');alloc=read(P/'native.log','VR1_ALLOC')
sources=read(P/'native.log','VR1_SOURCE');unsupported=read(P/'native.log','VR1_UNSUPPORTED')
external=read(P/'external.log','VR1_EXT') if (P/'external.log').exists() else []
tols=[1e-3,1e-4,1e-5,1e-6,1e-7,1e-8,1e-9]
arms={c: ['protected','fourier-paired','fourier-complex'] if c in ('box2','box3') else ['protected','fourier-paired'] if c=='sphere' else ['protected'] for c in cases}
expected={(c,a,t) for c in cases for a in arms[c] for t in tols}
groups=collections.defaultdict(list)
for r in native: groups[(r['case'],r['arm'],r['rtol'],r['phase'])].append(r)
ag={}
for r in alloc:
    k=(r['case'],r['arm'],r['rtol']);assert k not in ag;ag[k]=r
eg=collections.defaultdict(list)
for r in external:eg[(r['case'],r['rtol'])].append(r)
points=[]
for c,a,t in sorted(expected):
    for phase in ['first','repeat']:
        rows=groups[c,a,t,phase]
        complete=len(rows)==3 and {r['rep'] for r in rows}==set(range(3))
        ok=complete and all(r['result']['success'] for r in rows)
        errs=[r['result']['error'] for r in rows if r['result']['success']]
        times=[r['solve_ns']+(r['setup_ns'] if phase=='first' else 0) for r in rows]
        p=dict(case=c,arm=a,rtol=t,phase=phase,n_repeats=len(rows),successful=ok,error_max=max(errs) if errs else None,median_ns=st.median(times) if times else None,min_ns=min(times) if times else None,max_ns=max(times) if times else None)
        if ok:
            w=rows[0]['result']['counters']
            same_work=all(r['result']['counters']==w for r in rows)
            p.update(error_plus_ref=p['error_max']+cases[c]['reference_uncertainty_proxy'],accepted=rows[0]['result']['accepted_steps'],rejected=rows[0]['result']['rejected_steps'],attempts=rows[0]['result']['attempts'],same_work=same_work,counters=w,driver_work=rows[0]['result']['driver_work'],mass_defect_max=max([r['result']['mass_defect'] for r in rows if r['result']['mass_defect'] is not None],default=None))
        if (c,a,t) in ag:
            ar=ag[c,a,t];p['allocation']=ar['solve'];p['setup_allocation']=ar['setup'];p['allocation_result_matches']=ar['result'].get('counters')==rows[0]['result'].get('counters') if rows else False
        points.append(p)
extpoints=[]
for c in cases:
    for t in tols:
        rs=eg[c,t];ok=len(rs)==3 and {r['rep'] for r in rs}==set(range(3)) and all(r['success'] for r in rs)
        p=dict(case=c,arm='scipy-radau',rtol=t,n_repeats=len(rs),successful=ok)
        if ok:p.update(error_max=max(r['error'] for r in rs),error_plus_ref=max(r['error'] for r in rs)+cases[c]['reference_uncertainty_proxy'],median_ns=st.median(r['elapsed_ns'] for r in rs),accepted=rs[0]['accepted_steps'],nfev=rs[0]['nfev'],njev=rs[0]['njev'],nlu=rs[0]['nlu'])
        extpoints.append(p)
matches=[]
for c in cases:
    for phase in ['first','repeat']:
        for ceiling in [1e-5,1e-7,1e-9]:
            row={'case':c,'phase':phase,'ceiling':ceiling,'selected':{}}
            for a in arms[c]+['scipy-radau']:
                pool=extpoints if a=='scipy-radau' else points
                good=[p for p in pool if p['case']==c and p['arm']==a and (a=='scipy-radau' or p['phase']==phase) and p['successful'] and p['error_plus_ref']<=ceiling]
                if not good:row['selected'][a]=None;continue
                pick=min(good,key=lambda p:(p['median_ns'],p['rtol']))
                row['selected'][a]={k:v for k,v in pick.items() if k not in ['case','arm','phase','n_repeats','successful']}
            base=row['selected']['protected']
            row['native_speedup']={a:base['median_ns']/p['median_ns'] for a,p in row['selected'].items() if a.startswith('fourier') and p and base}
            matches.append(row)
# Verify coverage, counters and numeric identity, report instead of hiding incomplete results.
out={'timing_authority':'diagnostic_only','native_timed_rows':len(native),'expected_native_timed_rows':len(expected)*6,'allocation_rows':len(alloc),'expected_allocation_rows':len(expected),'external_rows':len(external),'expected_external_rows':len(cases)*len(tols)*3,'native_success_rows':sum(r['result']['success'] for r in native),'allocation_success_rows':sum(r['result']['success'] for r in alloc),'external_success_rows':sum(r['success'] for r in external),'source_checks':sources,'unsupported':unsupported,'points':points,'external_points':extpoints,'matched_ceiling':matches}
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('COVERAGE', {k:v for k,v in out.items() if k.endswith('_rows')})
print('SOURCE',sources)
for r in matches:
    if r['phase']!='repeat':continue
    print(r['case'],r['ceiling'],{k:(round(v['median_ns']/1e6,4),v['rtol'],v['error_max'],v.get('accepted'),v.get('rejected')) if v else None for k,v in r['selected'].items()}, {k:round(v,3) for k,v in r['native_speedup'].items()})
print('ALLOC_CALLBACK_MAX',max((r['solve']['callback_interval_requests'] for r in alloc),default=None))
print('REPEAT_IDENTICAL_WORK',sum(p.get('same_work',False) for p in points),len(points))
print('MASS_MAX',max((p['mass_defect_max'] for p in points if p.get('mass_defect_max') is not None),default=None))
assert len(native)==len(expected)*6 and len(alloc)==len(expected) and len(external)==len(cases)*len(tols)*3
assert set(ag)==expected and len(sources)==len(cases)
assert all(p.get('same_work',False) and p['allocation_result_matches'] for p in points)
