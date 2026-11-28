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
pts={(p['case'],p['arm'],p['rtol']):p for p in r['points'] if p['successful']}
assert len(pts)==248
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 p=pts[k];w=p['result']['work']
 return p['error_plus_proxy'],w['jvp_calls'],w['orthogonalization_inner_products'],p['median_total_ns']
def valid(k):
 p=pts[k];return p['audit_parity'] and p['allocation_parity'] and p['audit']['failures']==0 and p['audit'].get('kernel_failures',0)==0
def front(c,subset):
 g=[k for k in subset if k[0]==c and valid(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k))) for q in g)]
for _ in range(16384):
 a=bandit.pick(rng)
 if a=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[0]==p[0] and q!=p and (q[1]==p[1] or q[2]==p[2])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and valid(k) and k in front(k[0],seen))
 bandit.update(a,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={c:[{'arm':k[1],'rtol':k[2],'objectives':obj(k)} for k in sorted(front(c,seen))] for c in sorted({k[0] for k in keys})}
routes=explore('VigilODE same-tableau line stage solver: source-aware q selection plus exact scalar line direct solve passed scoped visible benchmark; exact-shift cache no reuse in free adaptive main trajectory. FFT dominates separable 2D and sphere, direct line faster for tested 1D. Stop tuning line heuristics. Next return to original research goal: actual causal-depth reduction of generic fifth-order Jacobian-free stiff/oscillatory integrators. Revisit existing pexprb54s4, ppsw1 and graph-Schur/prefix modules; derive causal DAG and order/stability constraints for new low-depth Rosenbrock or peer method; compare against shipped and strong P1 with fixed achieved-error and total speculative work, preserve original G0 thresholds and nonnormal/oscillatory failure evidence. Separate same-tableau concurrency from new methods and source-specific spatial routes.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'visited':len(seen),'mutation_proposals':mut,'pareto_by_case':fronts,'objectives':['endpoint_error_plus_proxy','jvp_calls','orthogonalization_inner_products','median_total_ns_diagnostic_only'],'finite_admitted':[a for a,s in r['summary'].items() if s.get('admitted')],'next_routes':routes,'decision':'close VR2 diagnostic; AD is research default comparator for applicable structured path, AQ simple axis comparator, AR cache optional only; no global default promotion','next_candidates':[{'id':'VR3A-causal-depth-order-stability','status':'proposal_only','method':'existing pexprb54s4 and ppsw1, explicit DAG and order conditions, generic stiff/oscillatory tests'},{'id':'VR3B-new-low-depth-row-or-peer','status':'proposal_only'}]}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'],'finite',out['finite_admitted'])
