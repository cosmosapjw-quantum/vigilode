from pathlib import Path
import json,collections,statistics as st,math
P=Path(__file__).resolve().parent
def rd(f,k):return [json.loads(l.split(' ',1)[1])for l in (P/f).read_text().splitlines()if l.startswith(k+' ')]
refs={c['id']:c for c in json.loads((P/'REFERENCES.json').read_text())['cases']}
runs=rd('native.log','VR3E_RUN');base=rd('native.log','VR3E_BASE');audits=rd('native.log','VR3E_AUDIT');threads=rd('native.log','VR3E_THREAD');batch=rd('batch.log','VR3E_BATCH')
assert len(runs)==480 and len(base)==120 and len(audits)==160 and len(threads)==40 and len(batch)==480
g=collections.defaultdict(list);a={(x['case'],x['table'],x['N'],x['threads']):x for x in audits}
for r in runs:g[r['case'],r['table'],r['N'],r['threads']].append(r)
points=[]
for k,v in sorted(g.items()):
 x=v[0];au=a[k];ok=len(v)==3 and all(z['result']['success']for z in v);parity=all(z['parity']for z in v[1:]) and au['parity']
 points.append(dict(case=k[0],arm=k[1]+'T'+str(k[3]),N=k[2],median_ns=st.median(z['ns']for z in v),success=ok,parity=parity,result=x['result'],audit=au['audit'],allocation=au['alloc'],error_plus_proxy=max(z['result']['error']for z in v)+refs[k[0]]['reference_uncertainty_proxy']if ok else None))
b=collections.defaultdict(list)
for r in base:b[r['case'],r['arm'],r['rtol']].append(r)
for k,v in sorted(b.items()):
 x=v[0];ok=len(v)==3 and all(z['result']['success']for z in v)
 points.append(dict(case=k[0],arm=k[1],rtol=k[2],median_ns=st.median(z['ns']for z in v),success=ok,parity=all(z['parity']for z in v[1:]),result=x['result'],error_plus_proxy=max(z['result']['error']for z in v)+refs[k[0]]['reference_uncertainty_proxy']if ok else None))
arms=sorted({x['arm']for x in points});matches=[]
for c in refs:
 for e in [1e-5,1e-7,1e-9]:
  sel={}
  for arm in arms:
   eligible=[x for x in points if x['case']==c and x['arm']==arm and x['success']and x['parity']and x['error_plus_proxy']<=e and x.get('audit',{}).get('raw_violations',0)==0]
   sel[arm]=min(eligible,key=lambda x:x['median_ns']) if eligible else None
  matches.append(dict(case=c,ceiling=e,selected=sel))
summary={}
for arm in arms:
 p=[x for x in points if x['arm']==arm];m=[(x['selected'][arm],x['selected']['P1'])for x in matches if x['selected'][arm]and x['selected']['P1']]
 q=[x for x in p if 'audit'in x];v=dict(groups=len(p),success=sum(x['success']for x in p),parity=sum(x['parity']for x in p),matched=len(m),speedup=st.median(y['median_ns']/x['median_ns']for x,y in m)if m else None,jvp_ratio=st.median(x['result']['work']['jvp_calls']/max(1,y['result']['work']['jvp_calls'])for x,y in m)if m else None,anchor_clean_matches=sum(x.get('audit',{}).get('anchor_violations',0)==0 and x.get('audit',{}).get('rounded_anchor_violations',0)==0 for x,y in m))
 if q:v.update({k:sum(x['audit'][k]for x in q)for k in ['raw_checks','raw_violations','anchor_checks','anchor_violations','rounded_anchor_violations']},zero_alloc=sum(x['allocation']['allocation']['requests']==0 for x in q),all_alloc=len(q))
 summary[arm]=v;print('ARM',arm,v)
groups=collections.defaultdict(list)
for r in batch:groups[r['case'],r['table'],r['N'],r['step'],r['arm']].append(r)
bm=[]
for k,v in sorted(groups.items()):
 if k[-1]=='IND':continue
 z=groups[k[:-1]+('IND',)]
 bm.append(dict(case=k[0],table=k[1],N=k[2],step=k[3],arm=k[4],all_pass=all(x['success']for x in v+z),speedup=st.median(x['ns']for x in z)/st.median(x['ns']for x in v),jvp_speedup=z[0]['work']['jvp_calls']/max(1,v[0]['work']['jvp_calls']),ortho_speedup=z[0]['work']['orthogonalization_inner_products']/max(1,v[0]['work']['orthogonalization_inner_products']),alloc=st.median(x['allocation']['requests']for x in v),ind_alloc=st.median(x['allocation']['requests']for x in z)))
bs={}
for arm in ['BLOCK','SEED','PROJ']:
 q=[x for x in bm if x['arm']==arm];bs[arm]=dict(batches=len(q),pass_batches=sum(x['all_pass']for x in q),median_speedup=st.median(x['speedup']for x in q),median_jvp_speedup=st.median(x['jvp_speedup']for x in q),median_ortho_speedup=st.median(x['ortho_speedup']for x in q),speed_wins=sum(x['speedup']>1 for x in q),jvp_wins=sum(x['jvp_speedup']>1 for x in q));print('BATCH',arm,bs[arm])
dense=json.loads((P/'DENSE_VARIABLE.json').read_text())['rows'];assert len(dense)==144
orders=[]
for c in ['coupled','stiff_coupled','osc']:
 for t in ['P6B','P6C','R110','M1','M2','SC1']:
  for grid in ['uniform','alternating']:
   q=sorted([x for x in dense if x['case']==c and x['table']==t and x['grid']==grid],key=lambda x:x['N'])
   e=[x['error']for x in q];p=[math.log(x/y,2)if x and y else None for x,y in zip(e,e[1:])]
   orders.append(dict(case=c,table=t,grid=grid,errors=e,orders=p))
   if c=='coupled':print('ORDER',t,grid,e,p)
print('DENSE',len(dense),sum(x['success']for x in dense),'max error',max(x['error']for x in dense if x['success']))
for table in ['M1','SC1']:
 a=[x for x in points if x['arm']==table+'T1'];b=[x for x in points if x['arm']==table+'T3'];d={(x['case'],x['N']):x for x in b};print('THREAD',table,st.median(x['median_ns']/d[x['case'],x['N']]['median_ns']for x in a))
out={'scope':'visible fixed-step peer vs adaptive P1, common ceilings diagnostic_only; raw-target admission is not original anchor admission','counts':{'peer_timed':len(runs),'peer_finite':sum(x['result']['success']for x in runs),'baseline_timed':len(base),'baseline_finite':sum(x['result']['success']for x in base),'audit_repeats':len(audits),'audit_parity':sum(x['parity']for x in audits),'thread_pairs':len(threads),'thread_parity':sum(x['same']for x in threads),'batch_calls':len(batch),'batch_success':sum(x['success']for x in batch),'dense_calls':len(dense),'dense_success':sum(x['success']for x in dense)},'summary':summary,'points':points,'matches':matches,'batch_summary':bs,'batch_matches':bm,'dense_orders':orders,'admitted':[]}
(P/'RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
