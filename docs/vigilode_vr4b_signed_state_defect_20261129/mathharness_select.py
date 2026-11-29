from pathlib import Path
import hashlib,json,zipfile,sys,random
P=Path(__file__).resolve().parent
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0';Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z)as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in m['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit
r=json.loads((P/'RESULTS.json').read_text());pts={}
for x in r['main_points']+r['joint_points']:
 k=tuple(x[y]for y in ['case','ic','goal','gb','sb','arm']);z=x['result']
 if 'signed'in z:valid=z['joint'];b=z['signed']['signed_end'];q=z['work']['max_signed_error_upper'];w=z['work']['counters']['rhs_calls']
 else:valid=z['accepted'];b=x['final']['state_upper'];q=x['final']['goal_upper'];w=z['work']['rhs_calls']
 pts[k]={'eligible':valid,'objectives':[x['ns'],w,b,q]}
assert len(pts)==120
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)]for k in keys if k[:len(p)]==tuple(p)})if len(p)<6 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def front(k):
 a=[q for q in seen if q[:5]==k and pts[q]['eligible']]
 return [q for q in a if not any(pts[z]['objectives']!=pts[q]['objectives']and all(x<=y for x,y in zip(pts[z]['objectives'],pts[q]['objectives']))for z in a)]
for _ in range(16384):
 arm=bandit.pick(rng)
 if arm=='mutation'and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[:5]==p[:5]and q!=p]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and pts[k]['eligible']and k in front(k[:5]));tree.backup(k,reward);bandit.update(arm,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
f={'|'.join(map(str,k)):[{'arm':q[-1],**pts[q]}for q in sorted(front(k))]for k in sorted({q[:5]for q in keys})}
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'visited':len(seen),'eligible':sum(v['eligible']for v in pts.values()),'mutation_proposals':mut,'pareto':sum(map(len,f.values())),'fronts':f,'scope':'measured route selector; no new algorithm generation or production adoption'}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print({k:v for k,v in out.items()if k!='fronts'})
