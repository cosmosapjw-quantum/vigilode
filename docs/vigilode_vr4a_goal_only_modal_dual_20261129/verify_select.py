from pathlib import Path
from fractions import Fraction as F
import json,hashlib,zipfile,sys,random,collections,statistics
P=Path(__file__).resolve().parent
r=json.loads((P/'RESULTS.json').read_text());ring=json.loads((P/'RING_RESULTS.json').read_text())
src=[json.loads(l.split(' ',1)[1])for l in (P/'native.log').read_text().splitlines()if l.startswith('VR4A_SOURCE ')]
# Exact dyadic independent check of original generator's row sum, positivity and spherical quotient.
edge_checks=0;commutation_checks=0
for x in src:
 n=x['n'];a=[]
 for i,row in enumerate(x['rows']):
  d=collections.defaultdict(F)
  for j,v in row:
   v=F.from_float(float(v));assert v>=0;edge_checks+=1
   if i!=j:d[j]+=v;d[i]-=v
  assert sum(d.values())==0
  a.append(d)
 if x['case']=='sphere':
  np,nt,_=x['shape'];assert n==np*nt
  reduced=[]
  for i in range(nt):
   d=collections.defaultdict(F)
   for j,v in a[i*np].items():d[j//np]+=v
   reduced.append(d)
  pa=collections.defaultdict(F)
  for i,row in enumerate(a):
   for j,v in row.items():pa[i//np,j]+=v
  for i in range(nt):
   for j in range(n):
    assert pa[i,j]==reduced[i][j//np]
    commutation_checks+=1
  for k,c in enumerate(x['goals']):
   invariant=all(all(v==c[j]for v in c[j:j+np])for j in range(0,n,np))
   assert invariant==(k<3)
points={}
for p in r['points']:
 key=(p['case'],p['goal'],p['k'],p['budget'],p['arm'])
 points[key]={'eligible':p['ok']and p['parity']and p['all_admitted'],'warm':p['median_ns'],'cold':p.get('cold_conservative_ns'), 'bound':p.get('receipt',{}).get('max_bound'), 'data':p}
for p in ring['points']:
 key=('sphere',p['goal'],p['k'],p['budget'],'RING')
 points[key]={'eligible':p['ok']and p.get('parity',False)and p.get('admitted',False),'warm':p['median_ns'],'cold':p.get('cold_ns'),'bound':p.get('receipt',{}).get('max_bound'),'data':p}
assert len(points)==256
checks=0
for k,p in points.items():
 d=p['data']
 if not d['ok']:continue
 for (a,b),(m,e)in zip(d['intervals'],d['mid_bound']):
  a,b,m,e=map(lambda x:F.from_float(float(x)),[a,b,m,e])
  assert a<=b and max(abs(a-m),abs(b-m))<=e
  checks+=1
 if p['eligible']:assert p['bound']<=k[3]
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0';Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z)as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in m['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT,ProposalBandit
keys=sorted(points);tree=UCT(lambda p:sorted({k[len(p)]for k in keys if k[:len(p)]==tuple(p)})if len(p)<5 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 p=points[k];return p['warm'],p['cold'],p['bound']
def front(prefix,subset):
 z=[k for k in subset if k[:4]==prefix and points[k]['eligible']]
 return [k for k in z if not any(obj(q)!=obj(k)and all(a<=b for a,b in zip(obj(q),obj(k)))for q in z)]
for _ in range(16384):
 arm=bandit.pick(rng)
 if arm=='mutation'and seen:
  p=rng.choice(sorted(seen));opts=[q for q in keys if q!=p and q[:4]==p[:4]]
  k=rng.choice(opts);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and points[k]['eligible']and k in front(k[:4],seen))
 tree.backup(k,reward);bandit.update(arm,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={}
for p in sorted({k[:4]for k in keys}):
 q=front(p,seen);assert q
 fronts['|'.join(map(str,p))]=[{'arm':k[-1],'warm_ns':obj(k)[0],'cold_ns':obj(k)[1],'bound':obj(k)[2]}for k in sorted(q)]
out={'exact_row_edge_checks':edge_checks,'exact_quotient_column_checks':commutation_checks,'exact_midpoint_radius_checks':checks,'archive_sha256':sha(Z),'manifest_files':len(m['files']),'visited':len(seen),'eligible':sum(x['eligible']for x in points.values()),'mutation_proposals':mut,'finite_pareto_points':sum(map(len,fronts.values())),'fronts':fronts,'scope':'actual measured route selection, no new runtime routing/qualification'}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print({k:v for k,v in out.items()if k!='fronts'})
