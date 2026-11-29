"""Finite portfolio policy search using authenticated midpoint measurements, not fresh algorithm generation."""
from pathlib import Path
import json,hashlib,zipfile,sys,random,statistics as S,math
P=Path(__file__).resolve().parent
M=P.parent/'vigilode_vr5a_release_switcher_20261129'
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0';Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z)as z:
 manifest=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in manifest['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit
from itertools import product
r=json.loads((M/'RESULTS.json').read_text())
meta={x['id']:x for x in json.loads((M/'MOL_REFERENCES.json').read_text())['cases']}
def classify(c):
 if 'radius'in c:return 'separable'
 d=len(c['cells'])
 if d==1:return 'cyclic' if c['bc'][0]=='P' else 'narrow'
 if all(x=='P'for x in c['bc']):return 'separable'
 return 'mixed2'if d==2 else 'mixed3'
labels=['narrow','cyclic','separable','mixed2','mixed3']
domains=[['BAND','AD','P1'],['AD','P1'],['FFT','P1'],['AQ','AD','C0','P1'],['AQ','AD','C0','P1']]
matches=r['mol_matches'];assert len(matches)==24
keys=list(product(*domains))
def evaluate(k):
 points=[];miss=0
 for x in matches:
  c=classify(meta[x['case']]);a=k[labels.index(c)];b=x['best']
  best=min(y['ns']for j,y in b.items()if j!='SWITCH')
  if a not in b:miss+=1;continue
  points.append({'case':x['case'],'ceiling':x['ceiling'],'class':c,'route':a,'ratio':b[a]['ns']/best,'p1_ratio':b[a]['ns']/b['P1']['ns'],'jvp':b[a]['result']['work']['jvp_calls']})
 ratios=[x['ratio']for x in points]
 return {'routes':dict(zip(labels,k)),'score':(miss,max(ratios),S.median(ratios),sum(ratios)),'points':points}
pts={k:evaluate(k)for k in keys}
tree=UCT(lambda p:domains[len(p)]if len(p)<len(domains)else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
for _ in range(32768):
 a=bandit.pick(rng)
 if a=='mutation'and seen:
  p=list(rng.choice(sorted(seen)));i=rng.randrange(len(domains));p[i]=rng.choice([x for x in domains[i]if x!=p[i]]);k=tuple(p);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);rew=float(fresh and pts[k]['score']==min(pts[v]['score']for v in seen))
 tree.backup(k,rew);bandit.update(a,rew)
 if len(seen)==len(keys):break
assert seen==set(keys)
best=min(keys,key=lambda k:(pts[k]['score'],k))
out={'source_sha256':sha(M/'RESULTS.json'),'reference_sha256':sha(M/'MOL_REFERENCES.json'),'archive_sha256':sha(Z),'manifest_files':len(manifest['files']),'visited':len(seen),'mutation_proposals':mut,'selected':pts[best],'policies':[pts[k]for k in keys],'scope':'VR5A measured endpoints, 24 ceilings; class from actual source metadata; static initial selection, line selection adaptive at factor time; no online oracle'}
(P/'PRIOR_SELECTION.json').write_text(json.dumps(out,indent=2)+'\n')
print(pts[best]['routes'],pts[best]['score'],'visited',len(seen),'mutations',mut)
