import json,pathlib,sys,collections as C,statistics as S,struct,math
B=pathlib.Path(sys.argv[1]);P=pathlib.Path(__file__).resolve().parent;O=pathlib.Path(sys.argv[2])
def load(name):return json.loads((B/name).read_text())
def read(name,tag):return [json.loads(l.split(' ',1)[1])for l in (B/name).read_text().splitlines() if l.startswith(tag+' ')]
def med(x):return S.median(x)if x else None
def groups(rows,fields):
 g=C.defaultdict(list)
 for x in rows:g[tuple(x[k]for k in fields)].append(x)
 return g
def same_bits(a,b):
 if a is None or b is None:return False
 if isinstance(a,list) and isinstance(b,list):
  return len(a)==len(b) and all(same_bits(x,y)for x,y in zip(a,b))
 return struct.pack('<d',a)==struct.pack('<d',b)
def reduce(raw,kind):
 out=[]
 for k,z in sorted(groups(raw,['case','arm','rtol']).items()):
  assert len(z)==3 and {x['rep']for x in z}=={0,1,2}
  assert all(x['parity']for x in z if x['rep'])
  a=z[0];r=a['result'];errors=[x.get('error',x['result'].get('error'))for x in z]
  out.append(dict(case=k[0],arm=k[1],rtol=k[2],ok=all(x['result']['success']for x in z),ns=med([x['ns']for x in z]),error=max(errors)if all(e is not None and math.isfinite(e)for e in errors)else None,work=r['work'],callbacks=a.get('callbacks'),route=a.get('route',r.get('route')),n=a.get('n'),attempts=r['attempts']))
 return out
def sumwork(rows,arms):
 return {a:{'groups':len(z),'ok':sum(x['ok']for x in z),'jvp':sum(x['callbacks']['jvp'] if x['callbacks'] is not None else x['work']['jvp_calls'] for x in z),'rhs':sum(x['work']['rhs_calls']for x in z),'attempts':sum(x['attempts']for x in z)}for a in arms for z in [[x for x in rows if x['arm']==a]]}
def match(rows,proxies,external=False):
 arms=sorted({x['arm']for x in rows})
 pts=[]
 for case,proxy in sorted(proxies.items()):
  for e in [1e-5,1e-7,1e-9]:
   best={}
   for a in arms:
    q=[x for x in rows if x['case']==case and x['arm']==a and x['ok']and x['error'] is not None and x['error']+proxy<=e]
    if q:best[a]=min(q,key=lambda x:x['ns'])
   ex=[x for x in best.values()if x.get('external')]
   pts.append(dict(case=case,ceiling=e,proxy=proxy,best=best,fastest_external=min(ex,key=lambda x:x['ns'])if ex else None))
 summary={}
 for a in ['RELEASE','DIRECT','ADAPT','P1','AQ','AD','C0','BAND','FFT']:
  z=[x for x in pts if a in x['best']]
  if not z:continue
  p=[x for x in z if 'P1'in x['best']];q=[x for x in z if x['fastest_external']];d=[x for x in z if 'DIRECT'in x['best']]
  native=lambda x:min(v['ns']for v in x['best'].values()if not v.get('external'))
  summary[a]=dict(coverage=len(z),targets=len(pts),matched_p1=len(p),median_speedup_p1=med([x['best']['P1']['ns']/x['best'][a]['ns']for x in p]),median_speedup_direct=med([x['best']['DIRECT']['ns']/x['best'][a]['ns']for x in d]),worst_vs_native_best=max(x['best'][a]['ns']/native(x)for x in z),external_pairs=len(q),external_wins=sum(x['best'][a]['ns']<x['fastest_external']['ns']for x in q),median_external_over_candidate=med([x['fastest_external']['ns']/x['best'][a]['ns']for x in q]))
 return {'summary':summary,'points':pts}
def ref_proxy(r):
 return max(v for l in r['independent_protocol']['levels'] for k,v in l.items() if 'disagreement'in k and isinstance(v,(float,int)))
refs={};ext=[];failures=[];counts={}
for c in ['canonical_strict','spatial']:
 a=load('external_'+c+'.json');f=load('external_'+c+'_fine.json')
 assert a['provenance']['source_identity']['status']==f['provenance']['source_identity']['status']=='VERIFIED_BUILD_SOURCE'
 assert a['corpus']['grid_points']==f['corpus']['grid_points']==2
 fr={x['problem']:x for x in f['references']}
 for r in a['references']:
  q=fr[r['problem']];same=same_bits(r['states'],q['states']);assert same
  refs[r['problem']]=dict(original=not r['disputed']and r['independent_protocol']['status']=='PASS',fine=not q['disputed']and q['independent_protocol']['status']=='PASS'and same,original_proxy=ref_proxy(r),fine_proxy=ref_proxy(q),same_bits=same)
 for r in a['rows']:
  z=r['repetitions'];assert len(z)==3
  ok=r['status']['kind']=='success'and r['deterministic']and all(x['status']['kind']=='success'and x['grid_points_completed']==2 for x in z)
  if r['comparator_fidelity']=='production':
   ext.append(dict(case=r['problem'],arm=r['arm'],rtol=r['rtol'],ok=ok,error=r['error_common'],ns=med([x['wall_ns']for x in z]),work=r['work'],callbacks=r['callbacks'],external=True))
  failures.extend(dict(case=r['problem'],arm=r['arm'],rtol=r['rtol'],status=x['status'])for x in z if x['status']['kind']!='success')
 counts[c]=dict(rows=len(a['rows']),timed=sum(len(x['repetitions'])for x in a['rows']),failures=a['failed_repetitions'])
raw=read('general_canonical_strict.log','VR5C_GENERAL')+read('general_spatial.log','VR5C_GENERAL')
native=reduce(raw,'general');assert len(raw)==672
g={(x['case'],x['arm'],x['rtol'],x['rep']):x for x in raw}
parity=[]
for x in raw:
 if x['arm']!='RELEASE':continue
 a='DIRECT'if x['n']<=8 else 'ADAPT';q=g[x['case'],a,x['rtol'],x['rep']]
 parity.append(same_bits(x['state'],q['state'])and x['result']['work']==q['result']['work']and x['callbacks']==q['callbacks'])
assert all(parity)
general=dict(timed=len(raw),groups=len(native),release_parity=sum(parity),summary=sumwork(native,['RELEASE','P1','DIRECT','ADAPT']))
for authority in ['original','fine']:
 proxies={k:v[authority+'_proxy']for k,v in refs.items()if v[authority]}
 general[authority]=match(native+ext,proxies,True)
mol={}
for phase,f in [('prior',P.parent/'vigilode_vr5a_release_switcher_20261129/MOL_REFERENCES.json'),('new',B/'NEW_MOL_REFERENCES.json')]:
 ref={x['id']:x['reference_uncertainty_proxy'] for x in json.loads(f.read_text())['cases']}
 raw=read('mol_'+phase+'.log','VR5C_MOL');rows=reduce(raw,'mol');audit=read('mol_'+phase+'.log','VR5C_AUDIT')
 g={(x['case'],x['arm'],x['rtol'],x['rep']):x for x in raw}
 p=[]
 for x in raw:
  if x['arm']!='RELEASE':continue
  q=g[x['case'],x['route'],x['rtol'],x['rep']]
  p.append(same_bits(x['result']['state'],q['result']['state'])and x['result']['work']==q['result']['work'])
 assert len(raw)==528 and all(p) and all(x['state_work_parity']for x in audit)
 mol[phase]=dict(timed=len(raw),groups=len(rows),release_parity=sum(p),summary=sumwork(rows,sorted({x['arm']for x in rows})),match=match(rows,ref),audit_checks=sum(x['audit']['checks']for x in audit),audit_failures=sum(x['audit']['failures']for x in audit),audit_max_ratio=max(x['audit']['max_ratio']for x in audit),audits=audit)
out=dict(reference_status=refs,external=counts,external_failures=failures,general=general,mol=mol,timing_authority='diagnostic_only')
O.write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('EXTERNAL',counts,'failed arms',C.Counter(x['arm']for x in failures))
print('REFERENCES',[(k,v['original'],v['fine'])for k,v in refs.items()])
print('GENERAL',general['summary'],'parity',general['release_parity'])
for a in ['original','fine']:
 print('MATCH',a,general[a]['summary'])
 for p in general[a]['points']:
  if p['ceiling']==1e-7:
   v=p['best'].get('RELEASE');e=p['fastest_external']
   print('CASE',p['case'],'release_ms',v['ns']/1e6 if v else None,'external',e['arm']if e else None,e['ns']/1e6 if e else None)
for phase,m in mol.items():
 print('MOL',phase,'audit',m['audit_checks'],m['audit_failures'],m['release_parity'],m['summary'])
 print('MATCH',phase,m['match']['summary'])
 for p in m['match']['points']:
  if p['ceiling']==1e-7:
   print('MOL_CASE',phase,p['case'],[(a,round(v['ns']/1e6,6),v['work']['jvp_calls'])for a,v in p['best'].items()if a in ['P1','RELEASE','AQ','C0','AD','FFT','BAND']])
