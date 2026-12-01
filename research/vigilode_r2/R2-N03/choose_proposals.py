import json,hashlib,random,sys,zipfile
from pathlib import Path
N=Path(__file__).resolve().parent;lock=json.loads((N.parent/'R2-N01/INPUT_LOCK.json').read_text())
H=Path(lock['mathharness_source']);Z=Path(lock['mathharness_archive'])
sha=lambda p:hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(Z)==lock['mathharness_sha256']
with zipfile.ZipFile(Z) as z:
 m=json.loads(z.read('mathharness-general-3.1.0/SHA256SUMS.json'))
 for f,h in m['files'].items():assert (H/f).resolve().is_relative_to(H.resolve()) and sha(H/f)==h
sys.path.insert(0,str(H))
from mathharness_general.search.primitives import UCT
# 2*(current refresh 1 x correction 0,1,2 + stale refresh 2/4 x depth0)
# =10 possible leaves. Depth>0 only meaningful after a residual failure.
# No stale proof transport is valid on these admitted nonnormal models.
keys=[(kind,refresh,depth) for kind in ('prepared_gmres','prepared_direct') for refresh,depth in ((1,0),(1,1),(1,2),(2,0),(4,0))]
tree=UCT(lambda p:sorted({k[len(p)] for k in keys if k[:len(p)]==p}) if len(p)<3 else [])
rng=random.Random(20261201);seen=set();trace=[]
for _ in range(12):
 k=tuple(tree.propose(rng));assert k in keys
 reward=int(k not in seen);seen.add(k);tree.backup(k,float(reward))
 trace.append({'proposal':k,'coverage_reward':reward,'feasibility':'REJECT_STALE' if k[1]!=1 else 'DEFER_CORRECTION_NO_EVIDENCE' if k[2] else 'ELIGIBLE'})
# Deterministic prior-registered mandatory ablation endpoints; UCT is coverage,
# not a guarantee that every legal leaf was proposed.
out={'registry':[{'key':k,'feasibility':'REJECT_STALE' if k[1]!=1 else 'DEFER_CORRECTION_NO_EVIDENCE' if k[2] else 'ELIGIBLE'} for k in keys],'actual_uct_calls':len(trace),'unique':len(seen),'trace':trace,'selected':[('prepared_gmres',1,0),('prepared_direct',1,0)],'why':'mandatory same-proof ablation; no cross-shift factor, no speculative correction search; exact represented structural admission first','archive_sha256':sha(Z),'reward_scope':'coverage only; no performance posterior update'}
(N/'PROPOSALS.json').write_text(json.dumps(out,indent=2)+'\n')
print('UCT proposals',len(trace),'unique',len(seen),'selected',out['selected'])
