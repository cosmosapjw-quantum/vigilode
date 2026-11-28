from pathlib import Path
import hashlib,json,zipfile,sys,random,collections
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
pts={(p['case'],p['arm'],p['rtol']):p for p in r['points']}
assert len(pts)==140 and sum(p['successful'] for p in pts.values())==128
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 p=pts[k];w=p['result']['work']
 return p['error_plus_proxy'],w['jvp_calls'],w['orthogonalization_inner_products'],p['median_ns']
def valid(k):
 p=pts[k];return p['successful'] and p['parity'] and p['result']['detail'].get('backend_residual_violations',0)==0
def front(c,subset):
 g=[k for k in subset if k[0]==c and valid(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k))) for q in g)]
for _ in range(8192):
 a=bandit.pick(rng)
 if a=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[0]==p[0] and q!=p and (q[1]==p[1] or q[2]==p[2])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and valid(k) and k in front(k[0],seen))
 bandit.update(a,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={c:[{'arm':k[1],'rtol':k[2],'objectives':obj(k)} for k in sorted(front(c,seen))] for c in sorted({k[0] for k in keys})}
routes=explore('Construct an actual new fifth-order one-step common-shift Rosenbrock-W scheme of causal depth 5 (or 6 if infeasible). Necessary conditions: arbitrary approximate J T=0 implies depth >=5; exact scalar J with common positive shift and depth 5, p5 L stable forces unique scalar A-stable gamma 0.27805384113645232493, certified by rational root isolation. Unknown sparse A,Gamma,b coefficients and embedded p4; enforce full colored rooted-tree order conditions rather than scalar stability only. Search width patterns [1,1,2,1,1], [1,2,2,1,1], [1,2,2,2,1], [1,1,2,2,2], allow alternative DAGs with >=6 stages. Treat known full-moment pexprb54s5 (depth 3, 3 independent nonlinear remainder nodes) as separate known exponential route; its phi kernel allocations are major current blocker. Do not claim new theorem or tableau existence. Existing PeerM4 needs dense starter and many steps; extrapolated Euler 15 solves 5 shifts fails scalar imaginary-axis A stability at i. Preserve strong P1 comparator. Design actual symbolic and numerical coefficient solve with independent order verification; no G0 changes.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'successful_points':sum(valid(k) for k in keys),'visited':len(seen),'mutation_proposals':mut,'pareto_by_case':fronts,'objectives':['endpoint_error_plus_proxy','jvp_calls','orthogonalization_inner_products','median_ns_diagnostic_only'],'next_routes':routes,'new_candidates':[{'id':'depth5-common-shift-row','gamma':0.2780538411364523,'status':'scalar_stability_necessary_screen_verified_tableau_unresolved','widths':[[1,1,2,1,1],[1,2,2,1,1],[1,2,2,2,1],[1,1,2,2,2]]},{'id':'depth6-common-shift-row','status':'proposal_only'},{'id':'known-pexprb54s5','status':'exact_moments_checked_not_implemented'},{'id':'linearly-implicit-euler-extrapolation5','status':'scalar_A_stability_FAIL'}],'decision':'next VR3B solve full order conditions for common-shift depth5/6; keep existing exponential and peer as reference only; preserve old G0 and negative results'}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'])
