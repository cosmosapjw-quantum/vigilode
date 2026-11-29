import json,pathlib,statistics as S,collections
p=pathlib.Path(__file__).resolve().parent
def rd(tag):return [json.loads(l.split(' ',1)[1])for l in (p/'ring.log').read_text().splitlines()if l.startswith(tag+' ')]
r=rd('VR4R_RUN');a=rd('VR4R_ALLOC');ss=rd('VR4R_SETUP')[0]
g=collections.defaultdict(list)
for x in r:g[x['goal'],x['k'],x['budget']].append(x)
base=json.loads((p/'RESULTS.json').read_text());src=next(x for x in base['sources']if x['case']=='sphere');pts=[];checks=overlap=0
for (goal,k,budget),v in g.items():
 ok=all(x['ok']for x in v);q={'goal':goal,'k':k,'budget':budget,'ok':ok,'median_ns':S.median(x['ns']for x in v)}
 if ok:
  x=v[0];q.update(receipt=x['receipt'],intervals=x['intervals'],mid_bound=x['mid_bound'],parity=all(z['parity']for z in v[1:]),admitted=x['receipt']['accepted']==k,cold_ns=q['median_ns']+ss['setup_ns'])
  j=['mass','mode','mix','local'].index(goal)
  for b,iv in enumerate(q['intervals']):
   z=src['reference_goals'][j][b];pr=src['proxy'][j][b];checks+=1;overlap+=iv[0]<=z+pr and iv[1]>=z-pr
  m=next(y for y in base['matches']if y['case']=='sphere'and y['goal']==goal and y['k']==k and y['budget']==budget)
  q['fft_speedup']=m['forward']['FFT']['ns']/q['median_ns']if m['forward']['FFT']else None
  q['fft_cold_speedup']=m['forward']['FFT']['ns']/q['cold_ns']if m['forward']['FFT']else None
  q['full_poisson_speedup']=m['direct']['POISSON']['ns']/q['median_ns']
  q['full_auto_speedup']=m['direct']['AUTO']['ns']/q['median_ns']
 else:q['error']=v[0]['error']
 q['allocation']=next(z for z in a if z['goal']==goal and z['k']==k and z['budget']==budget);pts.append(q)
out={'setup':ss,'points':pts,'counts':{'timed':len(r),'groups':len(g),'ok_calls':sum(x['ok']for x in r),'admitted_groups':sum(x.get('admitted',False)for x in pts),'parity_groups':sum(x.get('parity',False)for x in pts),'overlap':overlap,'checks':checks,'zero_alloc_success':sum(x['ok']and x['allocation']['requests']==0 for x in a),'refused_groups':sum(not x['ok']for x in pts)}}
(p/'RING_RESULTS.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print(out['counts'])
