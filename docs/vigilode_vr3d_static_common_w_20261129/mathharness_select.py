from pathlib import Path
import hashlib,json,zipfile,sys,random
P=Path(__file__).resolve().parent
H=Path.home()/'vigilode-preserved/20261125-final-preflight/harness/mathharness-general-3.1.0'
Z=Path.home()/'Dropbox/mathharness-general-3.1.0.zip'
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)=='937ddfd13e860162e6bf454d0b3178c64d34a59de5c0d1df98dc513020f678ee'
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for n,d in m['files'].items():
  f=(H/n).resolve();assert H in f.parents and sha(f)==d,n
sys.path.insert(0,str(H))
from mathharness_general.exploration import explore
from mathharness_general.search.primitives import UCT,ProposalBandit
r=json.loads((P/'RESULTS.json').read_text())
pts={(data,p['case'],p['arm'],p['rtol']):p for data in ['main','supplement']for p in r[data]['points']}
assert len(pts)==240
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)]for k in keys if k[:len(p)]==tuple(p)})if len(p)<4 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def valid(k):return pts[k]['success'] and pts[k]['repeat_parity'] and pts[k].get('audit',{}).get('audit',{}).get('violations',0)==0
def obj(k):
 p=pts[k];w=p['result']['work'];return p['error_plus_proxy'],w['jvp_calls'],w['orthogonalization_inner_products'],p['median_ns']
def front(data,case,subset):
 g=[k for k in subset if k[:2]==(data,case) and valid(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k)))for q in g)]
for _ in range(16384):
 a=bandit.pick(rng)
 if a=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[:2]==p[:2]and q!=p and (q[2]==p[2]or q[3]==p[3])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and valid(k) and k in front(k[0],k[1],seen))
 bandit.update(a,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={d+'|'+c:[{'arm':k[2],'rtol':k[3],'objectives':obj(k)}for k in sorted(front(d,c,seen))]for d,c in sorted({k[:2]for k in keys})}
routes=explore('VigilODE immutable depth5 13-stage and depth6 16-stage exact W5(4) common-W tables now run in native research example with existing P1 true residual GMRES. All finite candidates fail strong P1 work/time and target coverage, oscillator tight cap, 3-lane small n slower and occasional allocations. D6LL exact main/embedded L stability modestly improves some work, does not rescue G0. Preserve negative results and exact offline coefficients. Next bounded VR3E: do not keep adding expensive sweeps or fit online. Analyze cost/accuracy split and use shared-W multi-RHS block/seeded Krylov from existing modules with rigorous original residual, preallocated persistent lanes, test larger visible dimensions and stiff/oscillatory cases against strong P1, or choose stop if no realistic work-depth economy. Existing raw residual gain and signed adjoint provide diagnostic bounds, no universal nonlinear guarantee. Keep production HOLD and original G0.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'visited':len(seen),'mutation_proposals':mut,'pareto_by_run_case':fronts,'objectives':['error_plus_proxy','jvp_calls','orthogonalization_inner_products','median_ns_diagnostic_only'],'next_routes':routes,'admitted':[],'decision':'preserve exact W5(4) tables and native negative evidence; next VR3E one bounded shared-W multi-RHS economy discriminator, then VR4 rather than repeated tableau fit'}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n');print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'])
