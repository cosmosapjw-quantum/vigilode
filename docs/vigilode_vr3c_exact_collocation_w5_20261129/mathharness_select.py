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
pts={};old=P.parent/'vigilode_vr3b_offline_w5_tableau_20261129'
for arm,file,s in [('GAUSS',P/'GAUSS_PROTOTYPE_RESULTS.json',13),('RADAU',P/'RADAU_PROTOTYPE_RESULTS.json',13),('D5-58',old/'PROTOTYPE_RESULTS.json',58),('D6-10',old/'COMPACT_PROTOTYPE_RESULTS.json',10)]:
 for r in json.loads(file.read_text())['rows']:pts[r['case'],r['T'],arm,r['N']]={**r,'stage_count':s}
assert len(pts)==320
keys=sorted(pts);tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==tuple(p)}) if len(p)<4 else [])
bandit=ProposalBandit(['tree','mutation']);rng=random.Random(1729);seen=set();mut=0
def obj(k):
 r=pts[k];return (r['error'],r['N']*r['stage_count'],r['peak_stage_increment'])
def valid(k):return pts[k]['success'] and pts[k]['error'] is not None
def front(c,t,subset):
 g=[k for k in subset if k[:2]==(c,t) and valid(k)]
 return [k for k in g if not any(obj(q)!=obj(k) and all(a<=b for a,b in zip(obj(q),obj(k))) for q in g)]
for _ in range(16384):
 a=bandit.pick(rng)
 if a=='mutation' and seen:
  p=rng.choice(sorted(seen));k=rng.choice([q for q in keys if q[:2]==p[:2] and q!=p and (q[2]==p[2] or q[3]==p[3])]);mut+=1
 else:k=tuple(tree.propose(rng))
 fresh=k not in seen;seen.add(k);reward=float(fresh and valid(k) and k in front(k[0],k[1],seen))
 bandit.update(a,reward);tree.backup(k,reward)
 if len(seen)==len(keys):break
assert seen==set(keys)
fronts={c+'|'+t:[{'arm':k[2],'N':k[3],'objectives':obj(k)} for k in sorted(front(c,t,seen))] for c,t in sorted({k[:2] for k in keys})}
routes=explore('VigilODE exact offline W5(4) common shift depth5 13-stage Gauss and Radau unrolled preconditioned Picard collocation. Full W-tree exact, scalar main A/L embedded A stable, literal nearest rounding certified, lower signed scalar residual gain ~1.004 Radau versus 4.946 RODAS5P. Finite stiff T=.8J remains unstable at coarse step. Prior compact 10-stage root remains uncertified, rank 58/59 globally generic verified modulo primes; reversing embedded direction fixes finite scan and idealized polynomial but no exact compact proof. Next implement actual fixed table native research solver with three parallel common-W stage lanes, raw U transforms offline, preallocated workspace, use existing P1/AD/Fourier where applicable, check strong P1 error-matched work and time. Explore block multiple RHS and same-W stage solves, not changing true residual or tolerance; compare serial and T3 and avoid per-step coefficient rebuild. Original G0 and previous failures unchanged.',domain='numerical_analysis',max_routes=32)
out={'archive_sha256':sha(Z),'manifest_files':len(m['files']),'measured_points':len(pts),'new_measured_points':160,'historical_points':160,'visited':len(seen),'mutation_proposals':mut,'pareto_by_case_T':fronts,'objectives':['endpoint_error','stage_solve_count_fixed','peak_stage_increment'],'next_routes':routes,'decision':'RADAU and GAUSS exact research tables, RADAU primary given stiff nonlinear error and smaller scalar residual transfer, GAUSS comparator, 10-stage numerical lead only; proceed bounded native immutable-table implementation, no more numerical tableau fit unless discriminating'}
(P/'MATHHARNESS_SELECTION.json').write_text(json.dumps(out,indent=2,allow_nan=False)+'\n')
print('HARNESS',len(m['files']),len(pts),len(seen),mut,sum(map(len,fronts.values())),routes['route_count'])
