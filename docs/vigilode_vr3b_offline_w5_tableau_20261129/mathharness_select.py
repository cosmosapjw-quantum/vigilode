from pathlib import Path
import hashlib,json,zipfile,sys,random,math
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
pts={}
for arm,file,s in [('D5-58','PROTOTYPE_RESULTS.json',58),('D6-10','COMPACT_PROTOTYPE_RESULTS.json',10)]:
 for r in json.loads((P/file).read_text())['rows']:pts[r['case'],r['T'],arm,r['N']]={**r,'stage_count':s}
assert len(pts)==160
keys=sorted(pts)
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<4 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 r=pts[k];return (r['error'],r['N']*r['stage_count'],r['peak_stage_increment'])
def valid(k):return pts[k]['success'] and pts[k]['error'] is not None
def front(c,t,subset):
 g=[k for k in subset if k[:2]==(c,t) and valid(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k))) for q in g)]
for _ in range(8192):
 a=bandit.pick(rng)
 if a=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[:2]==p[:2] and q!=p and (q[2]==p[2] or q[3]==p[3])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and valid(k) and k in front(k[0],k[1],seen))
 bandit.update(a,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={c+'|'+t:[{'arm':k[2],'N':k[3],'objectives':obj(k)} for k in sorted(front(c,t,seen))] for c,t in sorted({k[:2] for k in keys})}
routes=explore('Full W-order fifth order offline tables: normalized Gamma=gamma L factors each fat-node tree weight. Exact rational rank-58 stage-basis construction at depth5 with common algebraic gamma=0.2780538411364523 and exact embedded A-stability; static f64 bits audited with directed intervals and residual_gain, but 58-stage witness is uneconomic and has huge stiff nonlinear internal stages. Depth6 10-stage coefficient lead has 58+1 maximum normalized residual 8.55e-54 and nontrivial rank-9 embedded nullspace, much better fixed-step diagnostics, but rank-deficient order Jacobian means no exact root certificate, embedded imaginary axis excess 5.47e-6. Next derive structural dependencies using elimination / polynomial ideals / exact symbolic parameter reduction (rank 51 of 59), do not certify a subset alone. Use exact algebraic gamma and certified root or parametrization; resolve embedded scalar stability by exact scalar numerator/sign screen without changing main order. Preserve offline coefficient bits and no online rebuild; use stage signed adjoint and residual-gain transfer, eventual allocation-free common-W P1 client. Historical V16 exact-J 17 plus W2 payoff FAIL, do not repeat weak conditions.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'visited':len(seen),'mutation_proposals':mut,'pareto_by_case_T':fronts,'objectives':['endpoint_error','stage_solve_count_fixed','peak_stage_increment'],'next_routes':routes,'next_candidates':[{'id':'D6-10-exactification','status':'high_precision_numerical_root_lead_not_certified','falsifier':'unproved residual-equation dependence or failed exact root certificate'},{'id':'D6-10-embedded-stability','status':'finite_scan_FAIL','falsifier':'positive imaginary axis modulus defect'},{'id':'D5-58-witness','status':'exact_exists_not_performance_candidate'}]}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'])
