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
matches=[x for x in r['general_matches']if x['authority']=='fine_supplement']
assert len(matches)==21
domains=[['DIRECT','PILOT','ADAPT']]*2
keys=list(product(*domains))
def score(k):
 a=[];miss=0
 for x in matches:
  arm=k[int(x['best']['P1']['n']>8)]
  if arm not in x['best']:miss+=1;continue
  a.append(x['best'][arm]['ns']/min(x['best'][q]['ns']for q in domains[0]if q in x['best']))
 return (miss,max(a),S.median(a),sum(a))
pts={k:score(k)for k in keys}
tree=UCT(lambda p:domains[len(p)]if len(p)<2 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
for _ in range(4096):
 a=bandit.pick(rng)
 if a=='mutation'and seen:
  p=list(rng.choice(sorted(seen)));i=rng.randrange(2);p[i]=rng.choice([x for x in domains[i]if x!=p[i]]);k=tuple(p);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);rew=float(fresh and pts[k]==min(pts[v]for v in seen))
 tree.backup(k,rew);bandit.update(a,rew)
 if len(seen)==len(keys):break
assert seen==set(keys)
best=min(keys,key=lambda k:(pts[k],k))
assert best==('DIRECT','ADAPT')
out={'source_sha256':sha(M/'RESULTS.json'),'archive_sha256':sha(Z),'manifest_files':len(manifest['files']),'visited':len(seen),'mutation_proposals':mut,'qualified_targets':len(matches),'selected':dict(zip(['small','large'],best)),'score':pts[best],'candidates':[{'policy':list(k),'score':pts[k]}for k in keys],'scope':'prior observed endpoint ceilings; training only, all seven fine-qualified problems; no online reference'}
(P/'PRIOR_SELECTION.json').write_text(json.dumps(out,indent=2)+'\n')
print(out)
