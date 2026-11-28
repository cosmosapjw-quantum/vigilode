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
assert len(pts)==160
keys=sorted(pts)
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 p=pts[k];w=p['result']['work']
 return p['error_plus_proxy'],w['jvp_calls'],w['orthogonalization_inner_products'],p['median_total_ns']
def valid(k):
 p=pts[k];return p['audit_parity'] and p['allocation_parity'] and p['audit']['reconstructed_failures']==0 and p['audit']['kernel_violations']==0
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
routes=explore('A same-W stage-image projection initial guess inside P1 reduced Arnoldi and orthogonalization but all rank/gain candidates failed the predeclared finite diagnostics: extra image/guard JVP, global error floors in nonnormal and oscillator, and CUSP restart budget increases for rank>=3. Preserve exact final true residual checks. Explore reuse of a final residual already computed by P1 (W u = b-r) with exact residual provenance, one-step projected proposal validation without duplicated operator application, spectral/resolvent-based contamination accounting and separate line-preconditioned structured path. Do not lower tolerance thresholds or treat residual gain as global error certification. No retry beyond original Arnoldi budget. Compare actual P1 on common achieved-error targets.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'visited':len(seen),'mutation_proposals':mut,'pareto_by_case':fronts,'objectives':['endpoint_error_plus_proxy','jvp_calls','orthogonalization_inner_products','median_total_ns_diagnostic_only'],'scoped_candidates_pass':[a for a,s in r['summary'].items() if s.get('all_scoped_diagnostics')],'next_routes':routes,'next_candidates':[{'id':'P1-residual-image-reuse','status':'proposal_only','condition':'actual residual vector at returned iterate bound to W; no extra image JVP; finite precision provenance and one mandatory true residual confirmation'},{'id':'P1-goal-sensitive-residual-screen','status':'proposal_only','condition':'resolvent/stage transfer and nonnormal amplification; no threshold relaxation'},{'id':'P1-line-preconditioning','status':'proposal_only','condition':'same W and true unpreconditioned residual, full cost including setup'}]}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'],'admitted',out['scoped_candidates_pass'])
