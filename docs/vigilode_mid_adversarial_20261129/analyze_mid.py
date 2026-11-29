import json,collections,statistics as S,math,pathlib,struct,gzip
P=pathlib.Path(__file__).resolve().parent
def load(n):return json.loads((P/n).read_text())
def rd(n,t):
 p=P/n
 data=p.read_text() if p.is_file() else gzip.open(str(p)+'.gz','rt').read()
 return [json.loads(l.split(' ',1)[1]) for l in data.splitlines() if l.startswith(t+' ')]
def group(rows,keys):
 g=collections.defaultdict(list)
 for x in rows:g[tuple(x[k]for k in keys)].append(x)
 return g
def med(a):return S.median(a) if a else None
def ok_ref(r):return r['status']['kind']=='success' and not r['disputed'] and r['independent_protocol']['status']=='PASS'
def proxy(r):
 a=[v for l in r['independent_protocol']['levels'] for k,v in l.items()if 'disagreement'in k and isinstance(v,(int,float))]
 return max(a) if a else None
def state_bits(s):
 return b''.join(struct.pack('<d',x) for row in s for x in row)
def fracratio(a,b):return a/b if b>0 else None
ceilings=[1e-5,1e-7,1e-9]
external=[];native=[];refs={};fail=[];source=[]
for c in ['canonical_strict','spatial']:
 x=load('external_'+c+'.json')
 assert x['provenance']['source_identity']['status']=='VERIFIED_BUILD_SOURCE'
 y=load('fine_'+c+'.json')if (P/('fine_'+c+'.json')).is_file() else None
 if y:assert y['provenance']['source_identity']['status']=='VERIFIED_BUILD_SOURCE'
 r2={r['problem']:r for r in y['references']}if y else {}
 for r in x['references']:
  k=r['problem'];q=r2.get(k);same=q is not None and state_bits(r['states'])==state_bits(q['states'])
  refs[k]={'original_pass':ok_ref(r),'original_proxy':proxy(r),'fine_pass':bool(q and ok_ref(q)),'fine_same_reference_bits':same,'fine_proxy':proxy(q)if q else None,'initial_levels':r['independent_protocol']['levels'],'fine_levels':q['independent_protocol']['levels']if q else None}
 for r in x['rows']:
  reps=r['repetitions'];ok=r['status']['kind']=='success' and len(reps)==3 and all(z['status']['kind']=='success'and z['grid_points_completed']==101 for z in reps)and r['deterministic']
  for z in reps:
   if z['status']['kind']!='success':fail.append({'case':r['problem'],'arm':r['arm'],'rtol':r['rtol'],'status':z['status'],'work':z['work'],'callbacks':z['callbacks']})
  external.append({'case':r['problem'],'arm':r['arm'],'rtol':r['rtol'],'task':'grid101','error':r['error_common'],'ok':ok,'ns':med([z['wall_ns']for z in reps]),'callbacks':r['callbacks'],'allocation':r['allocations'],'work':r['work'],'kind':'external_bench','fidelity':r['comparator_fidelity']})
 v=rd('native_'+c+'.log','MID_NATIVE')
 for k,a in group(v,['case','task','arm','rtol']).items():
  assert len(a)==3 and all(z['parity'] for z in a if z['rep'])
  r=a[0]
  native.append({'case':k[0],'task':k[1],'arm':k[2],'rtol':k[3],'error':max(z['error']for z in a)if all(z['error'] is not None for z in a)else None,'ok':all(z['result']['success']for z in a),'ns':med([z['ns']for z in a]),'callbacks':r['callbacks'],'allocation':r['allocation'],'work':r['result']['work'],'stats':r['result'].get('stats'),'workspace_bytes':r['result'].get('workspace_bytes'),'kind':'current_native'})
assert len(external)==864 and len(native)==336
print('REFERENCES',[(c,r['original_pass'],r['fine_pass'],r['fine_same_reference_bits'],r['original_proxy'],r['fine_proxy'])for c,r in refs.items()])
print('FAILURES',len(fail),collections.Counter((v['case'],v['arm'])for v in fail))
same=[]
for task in ['grid101','endpoint']:
 for a in ['P1','P2']:
  pairs=[]
  for x in native:
   if x['task']!=task or x['arm']!=a:continue
   z=next(z for z in native if z['case']==x['case']and z['task']==task and z['rtol']==x['rtol']and z['arm']=='S')
   if x['ok']and z['ok']:pairs.append((x,z))
  s={'task':task,'arm':a,'pairs':len(pairs),'median_speedup_vs_S_same_tol':med([z['ns']/x['ns']for x,z in pairs]),'median_jvp_reduction_vs_S':med([z['callbacks']['jvp']/max(1,x['callbacks']['jvp'])for x,z in pairs]),'median_column_reduction_vs_S':med([z['work']['linear_iterations']/max(1,x['work']['linear_iterations'])for x,z in pairs]),'median_alloc_bytes_ratio_vs_S':med([x['allocation']['heap_bytes']/max(1,z['allocation']['heap_bytes'])for x,z in pairs]),'jvp_sum':sum(x['callbacks']['jvp']for x,z in pairs),'S_jvp_sum':sum(z['callbacks']['jvp']for x,z in pairs),'failed_linear':sum(x['work']['linear_solve_failures']for x,z in pairs),'time_wins':sum(x['ns']<z['ns']for x,z in pairs)}
  same.append(s);print('SAME',s)
matched=[]
for authority in ['original','fine_supplement']:
 for case,r in refs.items():
  valid=r['original_pass'] if authority=='original' else r['fine_pass'] and r['fine_same_reference_bits']
  if not valid:continue
  uncertainty=r['original_proxy']if authority=='original'else r['fine_proxy']
  for task in ['grid101','endpoint']:
   p=[x for x in external+native if x['case']==case and x['task']==task]
   for lev in ceilings:
    best={}
    for a in sorted({x['arm']for x in p}):
     zz=[x for x in p if x['arm']==a and x['ok'] and x['error']is not None and x['error']+uncertainty<=lev]
     if zz:best[a]=min(zz,key=lambda x:x['ns'])
    ext=[v for k,v in best.items()if v.get('fidelity')=='production'];ex=min(ext,key=lambda x:x['ns']) if ext else None
    matched.append({'authority':authority,'case':case,'task':task,'ceiling':lev,'proxy':uncertainty,'best':best,'fastest_external':ex})
for a in ['original','fine_supplement']:
 for task in ['grid101','endpoint']:
  m=[x for x in matched if x['authority']==a and x['task']==task]
  print('MATCHED',a,task,'targets',len(m))
  for arm in ['S','P1','P2']:
   z=[x for x in m if arm in x['best']];p=[x for x in z if 'S'in x['best']];q=[x for x in z if x['fastest_external']]
   print(arm,len(z),'vs S',len(p),med([x['best']['S']['ns']/x['best'][arm]['ns']for x in p]),'vs external',len(q),med([x['fastest_external']['ns']/x['best'][arm]['ns']for x in q]))
  if task=='grid101':
   for x in m:
    p=x['best'].get('P1');q=x['fastest_external']
    print('TARGET',a,x['case'],x['ceiling'],p['rtol']if p else None,p['ns']if p else None,q['arm']if q else None,q['ns']if q else None)
# Actual native structured battery (new references)
rr={c['id']:c for c in load('STRUCTURE_REFERENCES.json')['cases']}
v=rd('structure.log','VR2C_RUN')+rd('structure_fft.log','VR2C_FFT');aud=rd('structure.log','VR2C_AUDIT')
au={(a['case'],a['arm'],a['rtol']):a for a in aud}
st=[]
for key,z in group(v,['case','arm','rtol']).items():
 assert len(z)==3
 r=z[0]['result'];assert all(q['result']==r for q in z)
 a=au.get(key);ok=all(q['result']['success']for q in z)
 if a:assert a['audit_parity']and a['allocation_parity'];ok=ok and a['audit']['failures']==0
 st.append(dict(case=key[0],arm=key[1],rtol=key[2],error=r['error'],ok=ok,ns=med([q['setup_ns']+q['solve_ns']for q in z]),result=r,audit=a))
print('STRUCTURE',len(v),len(st),len(aud),'audits',sum(x['audit']['checks']for x in aud),'fail',sum(x['audit']['failures']for x in aud),'probes',sum(len(x['probes'])for x in aud),'zero',sum(p['allocation']['requests']==0 for x in aud for p in x['probes']))
sm=[]
for case,r in rr.items():
 for e in ceilings:
  best={}
  for a in {x['arm']for x in st if x['case']==case}:
   z=[x for x in st if x['case']==case and x['arm']==a and x['ok']and x['error']is not None and x['error']+r['reference_uncertainty_proxy']<=e]
   if z:best[a]=min(z,key=lambda x:x['ns'])
  sm.append({'case':case,'ceiling':e,'best':best,'winner':min(best,key=lambda a:best[a]['ns'])if best else None})
ss={}
for a in ['P1','C0','AQ','AC','AD','AR','LP0','LP1','LP2','FFT']:
 z=[x for x in sm if a in x['best']];q=[x for x in z if 'P1'in x['best']]
 ss[a]={'coverage':len(z),'matched_p1':len(q),'median_speedup_p1':med([x['best']['P1']['ns']/x['best'][a]['ns']for x in q]),'median_jvp_ratio_p1':med([x['best'][a]['result']['work']['jvp_calls']/max(1,x['best']['P1']['result']['work']['jvp_calls'])for x in q]),'wins':sum(x['winner']==a for x in sm)}
 print('STRUCT_ARM',a,ss[a])
for x in sm:
 if x['ceiling']==1e-7:print('STRUCT_CASE',x['case'],x['winner'],[(a,round(v['ns']/1e6,5),v['rtol'],v['error'])for a,v in sorted(x['best'].items())if a in ['P1','C0','AQ','AD','AR','FFT']])
out={'external_rows':len(external),'native_rows':len(native),'reference_status':refs,'external_failures':fail,'same_input':same,'matches':matched,'structured':{'rows':len(st),'timed':len(v),'audit_runs':len(aud),'checks':sum(x['audit']['checks']for x in aud),'violations':sum(x['audit']['failures']for x in aud),'probes':sum(len(x['probes'])for x in aud),'zero_probes':sum(p['allocation']['requests']==0 for x in aud for p in x['probes']),'summary':ss,'matches':sm},'scope':'diagnostic-only; strict and supplemental reference gates separate; no output-contract conflation'}
(P/'MID_SUMMARY.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
