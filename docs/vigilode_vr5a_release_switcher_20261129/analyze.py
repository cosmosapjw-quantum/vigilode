import json, pathlib, collections, statistics as S, sys, math
P=pathlib.Path(__file__).resolve().parent
B=pathlib.Path(sys.argv[1]) if len(sys.argv)>1 else P
M=P.parent/'vigilode_mid_adversarial_20261129'
mid=json.loads((M/'MID_SUMMARY.json').read_text())
prior=json.loads((P/'PRIOR_SELECTION.json').read_text())
def read(f,tag):
 return [json.loads(l.split(' ',1)[1])for l in (B/f).read_text().splitlines()if l.startswith(tag+' ')]
def grouped(rows,fields):
 g=collections.defaultdict(list)
 for x in rows:g[tuple(x[k]for k in fields)].append(x)
 return g
def med(xs):return S.median(xs) if xs else None
def row(k,z,fields,mol=False):
 assert len(z)==3 and {x['rep']for x in z}=={0,1,2}
 assert all(x['parity']for x in z if x['rep'])
 assert all(x['result']==z[0]['result']for x in z)
 a=z[0];r=dict(zip(fields,k));e=[x['result'].get('error') if mol else x['error']for x in z]
 r.update(ok=all(x['result']['success']for x in z),error=max(e)if all(x is not None and math.isfinite(x)for x in e)else None,ns=med([x['ns']for x in z]),result=a['result'])
 if mol:r['route']=a['route']
 else:
  assert all(x['callbacks']==a['callbacks']for x in z);r.update(callbacks=a['callbacks'],allocation=a['allocation'],n=a['n'],band=a['band'])
 return r
g=read('general_canonical_strict.log','VR5A_RUN')+read('general_spatial.log','VR5A_RUN')
gf=['case','rtol','arm'];G=[row(k,z,gf)for k,z in sorted(grouped(g,gf).items())]
assert len(g)==576 and len(G)==192
Sref=mid['reference_status'];gs={}
for a in ['DIRECT','PILOT','ADAPT','P1','FD','JVP8']:
 q=[x for x in G if x['arm']==a];p=[(x,next(z for z in G if z['case']==x['case']and z['rtol']==x['rtol']and z['arm']=='P1'))for x in q if x['ok']]
 gs[a]={'groups':len(q),'completed':sum(x['ok']for x in q),'jvp':sum(x['callbacks']['jvp']for x in q),'rhs':sum(x['callbacks']['rhs']for x in q),'jac':sum(x['callbacks']['jac']for x in q),'median_same_tol_speedup_p1':med([z['ns']/x['ns']for x,z in p]),'median_alloc_bytes_ratio_p1':med([x['allocation']['heap_bytes']/max(1,z['allocation']['heap_bytes'])for x,z in p]),'routes':dict(collections.Counter(x['result'].get('route','P1')for x in q)),'switches':sum(x['result'].get('switches',0)for x in q),'discarded_attempts':sum(x['result'].get('discarded_attempts',0)for x in q)}
 print('GENERAL',a,gs[a])
for a in ['DIRECT','PILOT','ADAPT','FD']:assert gs[a]['jvp']==0
for x in G:
 if x['arm']=='JVP8':
  # actual original JVP callback count, not the internal work.jvp field
  assert x['callbacks']['jvp']==x['n']*x['result']['work']['jacobian_builds']
 if x['arm']=='ADAPT' and x['ok']:
  assert x['result']['accounting_complete']
  assert x['result']['rhs_total']==x['callbacks']['rhs'] and x['result']['jac_total']==x['callbacks']['jac'] and x['result']['jvp_total']==x['callbacks']['jvp']
 assert x['result']['attempts']<=100000
levels=[1e-5,1e-7,1e-9]
gm=[]
for authority in ['original','fine_supplement']:
 for case,r in Sref.items():
  valid=r['original_pass'] if authority=='original' else r['fine_pass'] and r['fine_same_reference_bits']
  if not valid:continue
  proxy=r['original_proxy']if authority=='original'else r['fine_proxy']
  for e in levels:
   best={}
   for a in sorted({x['arm']for x in G if x['case']==case}):
    q=[x for x in G if x['case']==case and x['arm']==a and x['ok'] and x['error'] is not None and x['error']+proxy<=e]
    if q:best[a]=min(q,key=lambda x:x['ns'])
   gm.append({'authority':authority,'case':case,'ceiling':e,'best':best,'proxy':proxy})
for authority in ['original','fine_supplement']:
 for a in gs:
  z=[x for x in gm if x['authority']==authority and a in x['best']];q=[x for x in z if 'P1'in x['best']];t=[x for x in z if 'DIRECT'in x['best']]
  print('G_MATCH',authority,a,len(z),len(q),med([x['best']['P1']['ns']/x['best'][a]['ns']for x in q]),'vsDIRECT',len(t),med([x['best']['DIRECT']['ns']/x['best'][a]['ns']for x in t]))
o=[x for x in G if x['case']=='oregonator'and x['rtol']==1e-10]
print('OREG',[(x['arm'],x['callbacks'],x['ns'],x['error'],x['result']['attempts'])for x in o])
# new structural experiment
src=read('mol.log','VR5M_SOURCE');m=read('mol.log','VR5M_RUN');mf=['case','rtol','arm'];Q=[row(k,z,mf,True)for k,z in sorted(grouped(m,mf).items())]
assert len(src)==8 and len(m)==528 and len(Q)==176
R={c['id']:c for c in json.loads((B/'MOL_REFERENCES.json').read_text())['cases']}
def kind(c):
 if len(c['cells'])==1:return 'line'
 if 'radius'in c or all(b=='P'for b in c.get('bc',[])):return 'separable'
 return 'mixed'
for x in src:assert x['route']==prior['selected']['routes'][kind(R[x['case']])]
for x in Q:
 if x['arm']=='SWITCH':
  y=next(y for y in Q if y['case']==x['case'] and y['rtol']==x['rtol'] and y['arm']==x['route'])
  assert x['result']==y['result']
 if x['arm']=='BAND':assert x['result']['work']['jvp_calls']==0
mm=[]
for case,r in R.items():
 for e in levels:
  best={}
  for a in sorted({x['arm']for x in Q if x['case']==case}):
   z=[x for x in Q if x['case']==case and x['arm']==a and x['ok']and x['error']is not None and x['error']+r['reference_uncertainty_proxy']<=e]
   if z:best[a]=min(z,key=lambda x:x['ns'])
  mm.append({'case':case,'ceiling':e,'class':kind(r),'best':best})
ms={}
for a in ['P1','AQ','AD','C0','SWITCH','FFT','BAND']:
 q=[x for x in Q if x['arm']==a];z=[x for x in mm if a in x['best']];p=[x for x in z if 'P1'in x['best']]
 ms[a]={'groups':len(q),'completed':sum(x['ok']for x in q),'coverage':len(z),'median_speedup_p1':med([x['best']['P1']['ns']/x['best'][a]['ns']for x in p]),'jvp':sum(x['result']['work']['jvp_calls']for x in q if x['ok']),'median_jvp_ratio_p1':med([x['best'][a]['result']['work']['jvp_calls']/max(1,x['best']['P1']['result']['work']['jvp_calls'])for x in p]),'worst_slowdown_vs_measured_best':max([x['best'][a]['ns']/min(y['ns']for y in x['best'].values())for x in z],default=None)}
 print('MOL',a,ms[a])
for x in mm:
 if x['ceiling']==1e-7:print('MOL_CASE',x['case'],[(a,round(v['ns']/1e6,5),v['result']['work']['jvp_calls'])for a,v in sorted(x['best'].items())])
out={'general_timed':len(g),'general_groups':len(G),'general_summary':gs,'general_points':G,'general_matches':gm,'oregonator_disputed_diagnostic':o,'mol_timed':len(m),'mol_groups':len(Q),'mol_source':src,'mol_summary':ms,'mol_points':Q,'mol_matches':mm,'scope':'same endpoint outputs, independent empirical reference gate; no external endpoint speed ranking; diagnostics only; source band analytic derivative evaluation not derivative-free'}
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
