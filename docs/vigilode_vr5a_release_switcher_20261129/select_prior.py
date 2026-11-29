"""Finite portfolio policy search using authenticated midpoint measurements, not fresh algorithm generation."""
from pathlib import Path
import json,hashlib,zipfile,sys,random,statistics as S,math
P=Path(__file__).resolve().parent
M=P.parent/'vigilode_mid_adversarial_20261129'
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0';Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z)as z:
 manifest=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in manifest['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit
r=json.loads((M/'MID_SUMMARY.json').read_text())
cases={c['id']:c for c in json.loads((M/'STRUCTURE_REFERENCES.json').read_text())['cases']}
def kind(c):
 if len(c['cells'])==1:return 'line'
 if 'radius'in c or all(b=='P'for b in c.get('bc',[])):return 'separable'
 return 'mixed'
matches=r['structured']['matches']
assert len(matches)==24
domains=[['AD','LP0','P1'],['FFT','P1'],['C0','AQ','AD','LP0','P1']]
from itertools import product
keys=list(product(*domains));labels=['line','separable','mixed']
def eval_policy(k):
 rows=[];miss=0
 for x in matches:
  cl=kind(cases[x['case']]);a=k[labels.index(cl)]
  b=x['best'];best=min(y['ns'] for y in b.values())
  if a not in b:miss+=1;continue
  p=b[a]
  rows.append({'case':x['case'],'ceiling':x['ceiling'],'class':cl,'route':a,'slowdown_oracle':p['ns']/best,'ratio_p1':p['ns']/b['P1']['ns'],'jvp':p['result']['work']['jvp_calls'],'p1_jvp':b['P1']['result']['work']['jvp_calls']})
 score=(miss,max([z['slowdown_oracle']for z in rows],default=1e12),S.median(z['ratio_p1']for z in rows),sum(z['ratio_p1']for z in rows))
 return dict(routes=dict(zip(labels,k)),score=score,rows=rows)
pts={k:eval_policy(k)for k in keys}
tree=UCT(lambda p:domains[len(p)]if len(p)<3 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
for _ in range(8192):
 a=bandit.pick(rng)
 if a=='mutation'and seen:
  p=list(rng.choice(sorted(seen)));i=rng.randrange(3);p[i]=rng.choice([x for x in domains[i]if x!=p[i]]);k=tuple(p);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);rew=float(fresh and pts[k]['score']==min(pts[v]['score']for v in seen))
 tree.backup(k,rew);bandit.update(a,rew)
 if len(seen)==len(keys):break
assert seen==set(keys)
best=min(keys,key=lambda k:(pts[k]['score'],k))
out={'archive_sha256':sha(Z),'manifest_files':len(manifest['files']),'mid_summary_sha256':sha(M/'MID_SUMMARY.json'),'mid_structure_sha256':sha(M/'STRUCTURE_REFERENCES.json'),'visited':len(seen),'mutation_proposals':mut,'selected':pts[best],'all_policies':[pts[k]for k in sorted(keys)],'scope':'same prior visible training conditions, minimax slowdown over measured oracle then median/total P1-relative time; not blind or online reference access'}
(P/'PRIOR_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('SELECTED',pts[best]['routes'],pts[best]['score'],'visited',len(seen),'mutations',mut)
