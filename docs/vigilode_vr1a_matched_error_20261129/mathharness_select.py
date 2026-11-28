"""Measured-point Pareto enumeration and next algorithm-internal proposals."""
from pathlib import Path
import hashlib, json, zipfile, sys, random, collections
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
data=json.loads((P/'RESULTS.json').read_text())
points={(p['case'],p['arm'],p['rtol']):p for p in data['points'] if p['phase']=='repeat' and p['successful']}
assert len(points)==70
keys=sorted(points)
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<3 else [])
rng=random.Random(1729);seen=set();bandit=ProposalBandit(['tree','mutation']);mut=0
def objectives(k):
    p=points[k]
    return (p['error_plus_ref'],p['median_ns'],p['allocation']['requested_bytes'])
def frontier(case,subset):
    g=[k for k in subset if k[0]==case]
    return [k for k in g if not any(objectives(q)!=objectives(k) and all(a<=b for a,b in zip(objectives(q),objectives(k))) for q in g)]
for _ in range(8192):
    arm=bandit.pick(rng)
    if arm=='mutation' and seen:
        old=rng.choice(sorted(seen)); choices=[k for k in keys if k[0]==old[0] and k!=old and (k[1]==old[1] or k[2]==old[2])]
        k=rng.choice(choices);mut+=1
    else:k=tuple(tree.propose(rng))
    fresh=k not in seen;seen.add(k)
    reward=float(fresh and k in frontier(k[0],seen))
    bandit.update(arm,reward);tree.backup(k,reward)
    if len(seen)==len(keys):break
assert seen==set(keys)
routes=explore('The protected matrix-free solver spends exactly 40 Arnoldi columns and 42 JVPs per completed stage on all five measured spatial cases. Design an opt-in same-tableau candidate based on projected residual early exit with mandatory true residual, budget-preserving continuation, stage-correlated starts and common-W reuse. Distinguish old V24 ColumnTested P1 and Doubling P2, which had budget-exhaustion failure, from a new refresh or restart mutation. Refuse on loss of residual authority or increased failures. Fourier exact structure remains an existing comparator, not evidence of generic speedup.',domain='numerical_analysis',max_routes=32)
f={c:[dict(arm=k[1],rtol=k[2],objectives=list(objectives(k))) for k in sorted(frontier(c,seen))] for c in sorted({k[0] for k in keys})}
out={'harness_archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(points),'visited':len(seen),'mutation_proposals':mut,'objectives':['scaled_endpoint_error_plus_reference_disagreement_proxy','median_repeat_solve_ns_diagnostic_only','allocation_requested_bytes_not_peak'],'pareto_by_case':f,'route_proposals':routes,'next_priority':'VR1-B existing P1/P2 and stronger nonnormal/oscillatory references; VR2 mutation only after actual baseline; V24 negative evidence preserved','candidate_mutations':[{'id':'p1-true-residual','status':'existing_opt_in_unmeasured_here'},{'id':'p2-budget-exhaustion','status':'existing_opt_in_historical_FAIL_unmeasured_here'},{'id':'budget-preserving-early-exit-continuation','status':'proposal_only'},{'id':'same-W-recycled-start-with-true-residual','status':'proposal_only'}]}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('MathHarness verified',len(m['files']),'measured',len(points),'visited',len(seen),'mutation proposals',mut,'Pareto points',sum(map(len,f.values())),'research routes',routes['route_count'])
