from pathlib import Path
import hashlib,json,zipfile,sys,random,statistics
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
assert len(pts)==96
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def admissible(k):
 p=pts[k];return p['audit_parity'] and p['allocation_parity'] and p['audit']['reconstructed_failures']==0 and p['audit']['kernel_violations']==0
def obj(k):
 p=pts[k];return (p['error_plus_proxy'],p['result']['work']['jvp_calls'],p['result']['work']['orthogonalization_inner_products'],p['median_total_ns'])
def front(c,subset):
 g=[k for k in subset if k[0]==c and admissible(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k))) for q in g)]
for i in range(8192):
 arm=bandit.pick(rng)
 if arm=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[0]==p[0] and q!=p and (q[1]==p[1] or q[2]==p[2])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and admissible(k) and k in front(k[0],seen))
 bandit.update(arm,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={c:[{'arm':k[1],'rtol':k[2],'objectives':obj(k)} for k in sorted(front(c,seen))] for c in sorted({k[0] for k in keys})}
routes=explore('Same-tableau stage solve acceleration with original W, true residual authority, and fixed 200 Arnoldi budget. P1 at 40-column cycle cap early terminates with projected residual and confirmation. P2 10/20/40 restarts lost two extra CUSP budget-exhaustion events. Investigate current-W stage correlated warm starts, shared Krylov basis projection with charged true-residual refusal and continuation, preallocated per-stage RHS correction, and line-preconditioned Krylov. A rejected projection must not silently consume extra budget or commit altered state. Include existing P1 as strong baseline, original S as protected comparator and P2 failure sentinel. No change of linear tolerance or original G0. Require actual measured reduction of total JVP/orthogonalization and zero warmed attempt heap allocation.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'visited':len(seen),'mutation_proposals':mut,'pareto_by_case':fronts,'objectives':['error_plus_reference_proxy','jvp_calls','orthogonalization_inner_products','median_total_ns_diagnostic_only'],'cusp_budget_exhaustion':{x['arm']:x['stage_stats']['budget_exhausted_solves'] for x in r['cusp']},'baseline_choice':'P1 primary strong research comparator; S protected; P2 separate candidate/negative evidence. No promotion. Stiff tight-tolerance ratio>3 retained.','next_routes':routes,'algorithm_mutations':[{'id':'P1-current-W-stage-correlated-start','status':'proposal_only','falsifier':'true residual failure, budget increase, no work benefit'},{'id':'P1-projection-reuse-preallocated','status':'proposal_only','falsifier':'nonidentical W, uncertified residual, extra allocation or work'},{'id':'P1-budget-aware-refresh','status':'proposal_only','falsifier':'extra CUSP budget exhaustion or stage rejection'},{'id':'P1-line-PC','status':'proposal_only','falsifier':'cost including setup fails matched-error improvement'}]}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'])
